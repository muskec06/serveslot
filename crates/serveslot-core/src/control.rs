//! Per-plugin control channel: handshake, then topic grants limited to what
//! the plugin's manifest declares.

use serveslot_proto::os::{AsFd, BorrowedFd, OwnedFd};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serveslot_proto::msg::{ErrorCode, Flow, Kind, Msg};
use serveslot_proto::{wire, PROTOCOL_VERSION, PROTOCOL_VERSION_MIN};

use crate::bus::Bus;
use crate::devices::Opened;
use crate::manifest::Manifest;

/// What one plugin may open.
#[derive(Debug, Clone, Default)]
pub struct Grants {
    pub name: String,
    pub publish: Vec<String>,
    pub subscribe: Vec<String>,
    pub connect: Vec<String>,
    /// Set once the plugin completed Hello (its readiness, faz-2/04).
    pub ready: Arc<AtomicBool>,
}

impl Grants {
    pub fn from_manifest(m: &Manifest) -> Self {
        Self {
            name: m.name.clone(),
            publish: m.publish.iter().map(|t| t.topic.clone()).collect(),
            subscribe: m.subscribe.iter().map(|t| t.topic.clone()).collect(),
            connect: m.needs.connect.clone(),
            ready: Arc::default(),
        }
    }
}

fn error(sock: &OwnedFd, code: ErrorCode, message: String) -> io::Result<()> {
    wire::send(sock, &Msg::Error { code, message }, &[])
}

/// How long the runtime waits for a TCP peer on a plugin's behalf.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Connects to a peer declared under `needs.connect` and hands the socket over.
fn connect(sock: &OwnedFd, grants: &Grants, addr: String) -> io::Result<()> {
    if !grants.connect.contains(&addr) {
        let msg = format!(
            "connect {addr} is not declared in the manifest of {}",
            grants.name
        );
        return error(sock, ErrorCode::NotPermitted, msg);
    }
    let attempt = || -> io::Result<std::net::TcpStream> {
        let mut last = io::Error::new(io::ErrorKind::NotFound, "address did not resolve");
        for sa in std::net::ToSocketAddrs::to_socket_addrs(addr.as_str())? {
            match std::net::TcpStream::connect_timeout(&sa, CONNECT_TIMEOUT) {
                Ok(s) => return Ok(s),
                Err(e) => last = e,
            }
        }
        Err(last)
    };
    match attempt() {
        #[cfg(unix)]
        Ok(stream) => {
            let fd = OwnedFd::from(stream);
            wire::send(sock, &Msg::Connected { addr }, &[fd.as_fd()])
        }
        // A socket does not travel as a duplicated handle: Windows needs
        // WSADuplicateSocketW (docs/plans/windows-kirilma.md).
        #[cfg(windows)]
        Ok(_) => error(
            sock,
            ErrorCode::ConnectFailed,
            format!("{addr}: brokered connections are not available on Windows yet"),
        ),
        Err(e) => error(sock, ErrorCode::ConnectFailed, format!("{addr}: {e}")),
    }
}

/// Serves one plugin until it closes the socket or misbehaves. `devices`
/// are handed over right after the handshake and closed on our side.
/// On Windows the channel's peer process (set by the supervisor) is
/// forgotten when the channel closes.
pub fn serve(sock: OwnedFd, grants: Grants, bus: Arc<Bus>, devices: Vec<Opened>) -> io::Result<()> {
    let r = serve_on(&sock, grants, bus, devices);
    #[cfg(windows)]
    serveslot_proto::platform::forget_peer(sock.as_fd());
    r
}

fn serve_on(sock: &OwnedFd, grants: Grants, bus: Arc<Bus>, devices: Vec<Opened>) -> io::Result<()> {
    let peer;
    // Lossless topics this connection already holds a cursor of: one cursor
    // per plugin and topic, a second subscription reads lossy.
    let mut cursors_held: Vec<String> = Vec::new();
    // recv_plain: a plugin sends no fds or handles (faz-8/06b).
    match wire::recv_plain(sock)? {
        None => return Ok(()),
        Some(Msg::Hello { version })
            if (PROTOCOL_VERSION_MIN..=PROTOCOL_VERSION).contains(&version) =>
        {
            peer = version;
            wire::send(
                sock,
                &Msg::Welcome {
                    version,
                    name: grants.name.clone(),
                    devices: devices.len() as u16,
                },
                &[],
            )?;
            for d in devices {
                wire::send(
                    sock,
                    &Msg::Device {
                        kind: d.kind,
                        backend: d.backend,
                        name: d.name,
                        items: d.items,
                    },
                    &[d.fd.as_fd()],
                )?;
            }
            grants.ready.store(true, Ordering::Relaxed);
        }
        Some(Msg::Hello { version }) => {
            return error(
                sock,
                ErrorCode::VersionMismatch,
                format!(
                    "runtime speaks protocol {PROTOCOL_VERSION_MIN}..={PROTOCOL_VERSION}, plugin {version}"
                ),
            );
        }
        Some(_) => return error(sock, ErrorCode::BadMessage, "expected Hello".into()),
    }
    while let Some(msg) = wire::recv_plain(sock)? {
        let (kind, topic) = match msg {
            Msg::Open { kind, topic } => (kind, topic),
            Msg::Connect { addr } => {
                connect(sock, &grants, addr)?;
                continue;
            }
            _ => {
                error(sock, ErrorCode::BadMessage, "expected Open".into())?;
                continue;
            }
        };
        let allowed = match kind {
            Kind::Publish => &grants.publish,
            Kind::Subscribe => &grants.subscribe,
        };
        if !allowed.contains(&topic) {
            error(
                sock,
                ErrorCode::NotPermitted,
                format!(
                    "{kind:?} {topic} is not declared in the manifest of {}",
                    grants.name
                ),
            )?;
            continue;
        }
        let Some(t) = bus.get(&topic) else {
            error(sock, ErrorCode::UnknownTopic, topic)?;
            continue;
        };
        let ring = match kind {
            Kind::Publish => t.ring_fd(),
            Kind::Subscribe => t.ring_ro_fd(),
        };
        // Protocol 5: flow control, with the cursors in pages of their own
        // (D-088). Older plugins read lossless topics as lossy ones: they
        // would look for cursors in the signal page, where none are now.
        let mut pages: Vec<BorrowedFd<'_>> = Vec::new();
        let flow = (peer >= 5).then(|| {
            let mut cursor = Flow::NO_CURSOR;
            if kind == Kind::Subscribe && !cursors_held.contains(&topic) {
                if let Some(&c) = t.cursors.get(&grants.name) {
                    cursor = c;
                    cursors_held.push(topic.clone());
                    pages.extend(t.cursor_page(c));
                }
            }
            if kind == Kind::Publish && t.lossless {
                pages = t.cursor_pages_ro();
            }
            Flow {
                lossless: t.lossless,
                cursor,
            }
        });
        #[cfg(unix)]
        let mut fds = vec![ring, t.signal_fd()];
        #[cfg(windows)]
        let mut fds = vec![ring, t.signal_fd(), t.event_fds()[0], t.event_fds()[1]];
        fds.extend(pages);
        wire::send(
            sock,
            &Msg::Granted {
                kind,
                topic: topic.clone(),
                record_size: t.record_size,
                capacity: t.capacity,
                ring_len: t.ring_len,
                signal_len: t.signal_len,
                flow,
            },
            &fds,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse;
    use std::path::Path;

    fn setup() -> (
        serveslot_sdk::Client,
        std::thread::JoinHandle<io::Result<()>>,
    ) {
        let text = "name='p'\nversion='1'\nexec='x'\npublish=[{topic='a',record_size=16}]\nsubscribe=[{topic='b',record_size=8}]\n[needs]\nconnect=['127.0.0.1:1']\n";
        let m = parse(Path::new("p/slot.toml"), text).unwrap();
        let loaded = crate::manifest::Loaded {
            file: "p/slot.toml".into(),
            manifest: m.clone(),
        };
        let bus = Arc::new(Bus::from_manifests(&[loaded]).unwrap());
        let (rt, plugin) = wire::pair().unwrap();
        let h = std::thread::spawn(move || serve(rt, Grants::from_manifest(&m), bus, vec![]));
        (serveslot_sdk::Client::from_fd(plugin).unwrap(), h)
    }

    #[test]
    fn grants_declared_topics_only() {
        let (c, h) = setup();
        assert_eq!(c.name(), "p");
        let mut p = c.publisher("a").unwrap();
        assert_eq!(p.record_size(), 16);
        p.send(b"hi").unwrap();
        assert_eq!(c.subscriber("b").unwrap().record_size(), 8);
        let e = c.subscriber("a").err().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            c.publisher("zzz").err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
        drop(c);
        h.join().unwrap().unwrap();
    }

    #[test]
    // Windows: brokered sockets need WSADuplicateSocketW (docs/plans/windows-kirilma.md).
    #[cfg(unix)]
    fn connects_only_to_declared_peers() {
        let (c, h) = setup();
        // Declared, nothing listening: the error says so.
        let e = c.connect("127.0.0.1:1").err().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::ConnectionRefused, "{e}");
        let e = c.connect("127.0.0.1:2").err().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied, "{e}");
        drop(c);
        h.join().unwrap().unwrap();

        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let grants = Grants {
            name: "p".into(),
            connect: vec![addr.clone()],
            ..Grants::default()
        };
        let (rt, plugin) = wire::pair().unwrap();
        let bus = Arc::new(Bus::default());
        let h = std::thread::spawn(move || serve(rt, grants, bus, vec![]));
        let c = serveslot_sdk::Client::from_fd(plugin).unwrap();
        let mut s = c.connect(&addr).unwrap();
        let (mut peer, _) = l.accept().unwrap();
        std::io::Write::write_all(&mut s, b"ping").unwrap();
        let mut b = [0u8; 4];
        std::io::Read::read_exact(&mut peer, &mut b).unwrap();
        assert_eq!(&b, b"ping");
        drop(c);
        h.join().unwrap().unwrap();
    }

    #[test]
    fn version_mismatch_is_refused() {
        let bus = Arc::new(Bus::default());
        let (rt, plugin) = wire::pair().unwrap();
        let h = std::thread::spawn(move || serve(rt, Grants::default(), bus, vec![]));
        wire::send(&plugin, &Msg::Hello { version: 999 }, &[]).unwrap();
        let (m, _) = wire::recv(&plugin).unwrap().unwrap();
        assert!(matches!(
            m,
            Msg::Error {
                code: ErrorCode::VersionMismatch,
                ..
            }
        ));
        h.join().unwrap().unwrap();
    }

    #[test]
    fn lossless_topic_grants_one_cursor_per_plugin() {
        let pubm = parse(
            Path::new("a/slot.toml"),
            "name='a'\nversion='1'\nexec='x'\npublish=[{topic='v',record_size=16,capacity=4,lossless=true}]\n",
        )
        .unwrap();
        let subm = parse(
            Path::new("b/slot.toml"),
            "name='b'\nversion='1'\nexec='x'\nsubscribe=[{topic='v',record_size=16}]\n",
        )
        .unwrap();
        let loaded: Vec<_> = [&pubm, &subm]
            .iter()
            .map(|m| crate::manifest::Loaded {
                file: "x".into(),
                manifest: (*m).clone(),
            })
            .collect();
        let bus = Arc::new(Bus::from_manifests(&loaded).unwrap());
        let connect = |m: &Manifest| {
            let (rt, plugin) = wire::pair().unwrap();
            let (g, b) = (Grants::from_manifest(m), bus.clone());
            std::thread::spawn(move || serve(rt, g, b, vec![]));
            serveslot_sdk::Client::from_fd(plugin).unwrap()
        };
        let (pc, sc) = (connect(&pubm), connect(&subm));
        let mut p = pc.publisher("v").unwrap();
        assert!(p.is_lossless());
        p.set_send_timeout(Some(std::time::Duration::from_millis(20)));
        let mut s = sc.subscriber("v").unwrap();
        assert!(s.is_lossless());
        // A second subscription of the same plugin reads lossy.
        assert!(!sc.subscriber("v").unwrap().is_lossless());
        for i in 0u8..4 {
            p.send(&[i]).unwrap();
        }
        assert!(p.send(b"x").is_err(), "full ring must hold the publisher");
        assert_eq!(s.try_recv_with(|b| b[0]), Some(0));
        p.send(&[4]).unwrap();
        // The plugin exits: the runtime frees its cursor.
        std::mem::forget(s);
        bus.release_cursors("b");
        for i in 5u8..20 {
            p.send(&[i]).unwrap();
        }
    }

    /// Protocol 5: the publisher gets every cursor page read-only, a
    /// subscriber only its own; protocol 4 gets none and no flow (D-088).
    #[test]
    fn cursor_pages_go_only_to_their_reader_and_the_publisher() {
        let texts = [
            "name='a'\nversion='1'\nexec='x'\npublish=[{topic='v',record_size=16,lossless=true}]\n",
            "name='b'\nversion='1'\nexec='x'\nsubscribe=[{topic='v',record_size=16}]\n",
            "name='c'\nversion='1'\nexec='x'\nsubscribe=[{topic='v',record_size=16}]\n",
        ];
        let ms: Vec<Manifest> = texts
            .iter()
            .map(|t| parse(Path::new("x/slot.toml"), t).unwrap())
            .collect();
        let loaded: Vec<_> = ms
            .iter()
            .map(|m| crate::manifest::Loaded {
                file: "x".into(),
                manifest: m.clone(),
            })
            .collect();
        let bus = Arc::new(Bus::from_manifests(&loaded).unwrap());
        let base = if cfg!(windows) { 4 } else { 2 };
        let open = |m: &Manifest, version: u32, kind: Kind| {
            let (rt, plugin) = wire::pair().unwrap();
            let (g, b) = (Grants::from_manifest(m), bus.clone());
            std::thread::spawn(move || serve(rt, g, b, vec![]));
            wire::send(&plugin, &Msg::Hello { version }, &[]).unwrap();
            wire::recv(&plugin).unwrap().unwrap();
            let open = Msg::Open {
                kind,
                topic: "v".into(),
            };
            wire::send(&plugin, &open, &[]).unwrap();
            let (m, fds) = wire::recv(&plugin).unwrap().unwrap();
            (m, fds, plugin)
        };
        let (m, fds, _p) = open(&ms[0], 5, Kind::Publish);
        assert!(matches!(m, Msg::Granted { flow: Some(_), .. }), "{m:?}");
        assert_eq!(fds.len(), base + 2, "one page per subscriber");
        // The publisher's views are read-only.
        #[cfg(target_os = "linux")]
        for page in &fds[base..] {
            assert!(serveslot_sdk::map::Mapping::new(page, 64, true).is_err());
        }
        let (_, fds, _b) = open(&ms[1], 5, Kind::Subscribe);
        assert_eq!(fds.len(), base + 1, "its own page only");
        assert!(serveslot_sdk::map::Mapping::new(&fds[base], 64, true).is_ok());
        let (m, fds, _c) = open(&ms[2], 4, Kind::Subscribe);
        assert!(matches!(m, Msg::Granted { flow: None, .. }), "{m:?}");
        assert_eq!(fds.len(), base, "protocol 4: no pages, reads lossy");
    }

    #[test]
    fn protocol_3_plugins_still_get_topics() {
        let text =
            "name='p'\nversion='1'\nexec='x'\npublish=[{topic='a',record_size=16,lossless=true}]\n";
        let m = parse(Path::new("p/slot.toml"), text).unwrap();
        let loaded = crate::manifest::Loaded {
            file: "p/slot.toml".into(),
            manifest: m.clone(),
        };
        let bus = Arc::new(Bus::from_manifests(&[loaded]).unwrap());
        let (rt, plugin) = wire::pair().unwrap();
        let h = std::thread::spawn(move || serve(rt, Grants::from_manifest(&m), bus, vec![]));
        wire::send(&plugin, &Msg::Hello { version: 3 }, &[]).unwrap();
        let (m, _) = wire::recv(&plugin).unwrap().unwrap();
        assert!(matches!(m, Msg::Welcome { version: 3, .. }), "{m:?}");
        let open = Msg::Open {
            kind: Kind::Publish,
            topic: "a".into(),
        };
        wire::send(&plugin, &open, &[]).unwrap();
        let (m, fds) = wire::recv(&plugin).unwrap().unwrap();
        // No flow field: a protocol 3 decoder rejects trailing bytes.
        assert!(matches!(m, Msg::Granted { flow: None, .. }), "{m:?}");
        assert_eq!(fds.len(), if cfg!(windows) { 4 } else { 2 });
        drop(plugin);
        h.join().unwrap().unwrap();
    }
}
