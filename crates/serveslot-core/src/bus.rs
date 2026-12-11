//! Topic registry: one shared-memory ring per topic, created by the runtime
//! at startup and kept for its lifetime (a restarted publisher continues the
//! same ring, sequence numbers included).

use serveslot_proto::os::{AsFd, BorrowedFd, OwnedFd};
use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;

use serveslot_proto::layout::{self, *};

use crate::manifest::Loaded;

/// One topic's shared memory.
pub struct Topic {
    pub name: String,
    pub record_size: u32,
    pub capacity: u32,
    pub ring_len: u64,
    pub signal_len: u64,
    /// The publisher waits for subscribers (manifest `lossless`).
    pub lossless: bool,
    /// Lossless topics: cursor slot of each subscribing plugin, by name,
    /// fixed at startup.
    pub cursors: BTreeMap<String, u32>,
    /// One cursor page per cursor slot: (writable, read-only) handles. The
    /// subscriber of the slot gets the writable one, the publisher every
    /// read-only one (D-088).
    pages: Vec<(OwnedFd, OwnedFd)>,
    ring: OwnedFd,
    ring_ro: OwnedFd,
    signal: OwnedFd,
    /// Windows: wake-up events of the notify and release words, granted
    /// with the ring (faz-3/03).
    #[cfg(windows)]
    events: [OwnedFd; 2],
}

fn round_to_page(v: usize) -> u64 {
    let p = page_size();
    (v.div_ceil(p) * p) as u64
}

#[cfg(unix)]
fn page_size() -> usize {
    rustix::param::page_size()
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn page_size() -> usize {
    use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
    // SAFETY: FFI boundary; all-zero is a valid SYSTEM_INFO and the call
    // only fills it in.
    let mut si: SYSTEM_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: FFI boundary; `si` is a valid out-struct.
    unsafe { GetSystemInfo(&mut si) };
    si.dwPageSize as usize
}

fn sealed_memfd(name: &str, len: u64) -> io::Result<OwnedFd> {
    serveslot_proto::platform::shared_memory(name, len, true)
}

impl Topic {
    /// `capacity`: ring slots (the publisher's manifest), default
    /// [`layout::default_capacity`]. `cursors`: the subscribers of a
    /// lossless topic (empty for a lossy one).
    pub fn create(
        name: &str,
        record_size: u32,
        capacity: Option<u32>,
        lossless: bool,
        subscribers: &[String],
    ) -> io::Result<Self> {
        let capacity = capacity.unwrap_or_else(|| layout::default_capacity(record_size));
        let ring_len = round_to_page(layout::ring_len(record_size, capacity));
        let signal_len = round_to_page(SIGNAL_LEN_LOSSLESS);
        // Subscribers get a read-only descriptor: they cannot map the ring
        // writable, so they cannot corrupt what other subscribers read.
        let (ring, ring_ro) = serveslot_proto::platform::shared_memory_ro(name, ring_len)?;
        let mut header = [0u8; 16];
        header[OFF_MAGIC..OFF_MAGIC + 4].copy_from_slice(&RING_MAGIC.to_le_bytes());
        header[OFF_LAYOUT..OFF_LAYOUT + 4].copy_from_slice(&LAYOUT_VERSION.to_le_bytes());
        header[OFF_RECORD_SIZE..OFF_RECORD_SIZE + 4].copy_from_slice(&record_size.to_le_bytes());
        header[OFF_CAPACITY..OFF_CAPACITY + 4].copy_from_slice(&capacity.to_le_bytes());
        // Through a mapping: macOS shared memory has no pwrite.
        serveslot_sdk::map::Mapping::new(&ring, header.len(), true)?.write(0, &header);
        let signal = sealed_memfd(&format!("{name}.signal"), signal_len)?;
        let cursors: BTreeMap<String, u32> = if lossless {
            subscribers
                .iter()
                .take(MAX_CURSORS)
                .zip(0u32..)
                .map(|(n, i)| (n.clone(), i))
                .collect()
        } else {
            BTreeMap::new()
        };
        let pages = (0..cursors.len())
            .map(|i| {
                serveslot_proto::platform::shared_memory_ro(
                    &format!("{name}.cursor{i}"),
                    round_to_page(CURSOR_PAGE_LEN),
                )
            })
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Self {
            name: name.into(),
            record_size,
            capacity,
            ring_len,
            signal_len,
            lossless,
            cursors,
            pages,
            ring,
            ring_ro,
            signal,
            #[cfg(windows)]
            events: [
                serveslot_proto::platform::event()?,
                serveslot_proto::platform::event()?,
            ],
        })
    }

    /// Windows: the notify and release events (sent after the signal page).
    #[cfg(windows)]
    pub fn event_fds(&self) -> [BorrowedFd<'_>; 2] {
        [self.events[0].as_fd(), self.events[1].as_fd()]
    }

    /// Writable ring fd (publisher).
    pub fn ring_fd(&self) -> BorrowedFd<'_> {
        self.ring.as_fd()
    }

    /// Read-only ring fd (subscribers).
    pub fn ring_ro_fd(&self) -> BorrowedFd<'_> {
        self.ring_ro.as_fd()
    }

    pub fn signal_fd(&self) -> BorrowedFd<'_> {
        self.signal.as_fd()
    }

    /// The writable cursor page of slot `i` (its subscriber's).
    pub fn cursor_page(&self, i: u32) -> Option<BorrowedFd<'_>> {
        self.pages.get(i as usize).map(|p| p.0.as_fd())
    }

    /// Read-only views of every cursor page, in slot order (the publisher's).
    pub fn cursor_pages_ro(&self) -> Vec<BorrowedFd<'_>> {
        self.pages.iter().map(|p| p.1.as_fd()).collect()
    }

    /// Frees the cursor slot of `plugin` (after it exited), so the
    /// publisher does not wait for a subscriber that is gone.
    pub fn release_cursor(&self, plugin: &str) -> io::Result<()> {
        match self.cursors.get(plugin) {
            Some(&i) => {
                serveslot_sdk::release_cursor(
                    &self.signal,
                    self.signal_len,
                    &self.pages[i as usize].0,
                )?;
                // Our mapping of the release word has no event registered.
                #[cfg(windows)]
                serveslot_proto::platform::set_event(self.events[1].as_fd());
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Lossless topic with at least one subscriber cursor.
    pub fn has_cursors(&self) -> bool {
        self.lossless && !self.cursors.is_empty()
    }

    /// Lossless: the subscribers whose cursor holds back a full ring (the
    /// publisher has no room until they read), with their cursor. Each
    /// cursor sits in a page only its subscriber can write (D-088), so the
    /// one named is the one holding the topic back.
    pub fn blocking_readers(&self) -> io::Result<Vec<(String, u64)>> {
        use std::sync::atomic::Ordering::SeqCst;
        if !self.has_cursors() {
            return Ok(Vec::new());
        }
        let ring = serveslot_sdk::map::Mapping::new(&self.ring, HEADER_LEN, false)?;
        let written = ring.u64_at(OFF_WRITE_SEQ).load(SeqCst);
        let mut out = Vec::new();
        for (plugin, &i) in &self.cursors {
            // Cursor = next sequence number to read + 1; 0 = free.
            let c = serveslot_sdk::cursor_value(&self.pages[i as usize].1)?;
            if c != 0 && written >= (c - 1).saturating_add(u64::from(self.capacity)) {
                out.push((plugin.clone(), c));
            }
        }
        Ok(out)
    }

    fn info(&self) -> serveslot_sdk::TopicInfo {
        serveslot_sdk::TopicInfo {
            record_size: self.record_size,
            capacity: self.capacity,
            ring_len: self.ring_len,
            signal_len: self.signal_len,
            lossless: self.lossless,
            cursor: None,
        }
    }

    /// Every read-only cursor page, cloned (for an in-runtime view).
    fn cloned_pages_ro(&self) -> io::Result<Vec<OwnedFd>> {
        self.pages.iter().map(|p| p.1.try_clone()).collect()
    }

    /// A publisher inside the runtime (tests, injected data). The ring has a
    /// single writer: only use it on a topic no plugin publishes.
    pub fn publisher(&self) -> io::Result<serveslot_sdk::Publisher> {
        let mut fds =
            serveslot_sdk::TopicFds::new(self.ring.try_clone()?, self.signal.try_clone()?);
        fds.cursors = self.cloned_pages_ro()?;
        serveslot_sdk::Publisher::open(fds, self.info())
    }

    /// A read-only subscriber inside the runtime (diagnostics, tests); it
    /// sees every cursor ([`Subscriber::cursors`](serveslot_sdk::Subscriber::cursors)).
    pub fn subscriber(&self) -> io::Result<serveslot_sdk::Subscriber> {
        let mut fds =
            serveslot_sdk::TopicFds::new(self.ring_ro.try_clone()?, self.signal.try_clone()?);
        fds.cursors = self.cloned_pages_ro()?;
        serveslot_sdk::Subscriber::open(fds, self.info())
    }
}

/// All topics of a plugin set. Topics are shared: plugin control threads
/// keep the bus they started with, and adding a topic copies the map, not
/// the rings.
/// Cursor slot name reserved for the embedding application's reader of a
/// lossless topic (no plugin is called this: names cannot start with `@`).
pub const APP_CURSOR: &str = "@app";

/// How an application that embeds the runtime takes part in flow control
/// (empty for serveslotd).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AppFlow {
    /// Reserve an [`APP_CURSOR`] slot on every lossless topic, so the
    /// application can read it losslessly too. A free slot holds nobody back.
    pub cursor: bool,
    /// Topics the application publishes that are lossless. A plugin that
    /// publishes the topic decides its flow instead.
    pub lossless: Vec<String>,
}

#[derive(Default, Clone)]
pub struct Bus {
    topics: BTreeMap<String, Arc<Topic>>,
    app: AppFlow,
}

impl Bus {
    /// Creates a ring for every topic any manifest publishes or subscribes.
    pub fn from_manifests(plugins: &[Loaded]) -> io::Result<Self> {
        Self::with_app(plugins, AppFlow::default())
    }

    /// Like [`from_manifests`](Self::from_manifests), with the embedding
    /// application's part in flow control.
    pub fn with_app(plugins: &[Loaded], app: AppFlow) -> io::Result<Self> {
        let mut bus = Self {
            topics: BTreeMap::new(),
            app,
        };
        // The publisher's entry decides the ring's capacity and flow.
        let publisher = |name: &str| {
            plugins
                .iter()
                .flat_map(|l| &l.manifest.publish)
                .find(|t| t.topic == name)
        };
        let subscribers = |name: &str| -> Vec<String> {
            plugins
                .iter()
                .filter(|l| l.manifest.subscribe.iter().any(|t| t.topic == name))
                .map(|l| l.manifest.name.clone())
                .collect()
        };
        for l in plugins {
            for t in l.manifest.publish.iter().chain(&l.manifest.subscribe) {
                if !bus.topics.contains_key(&t.topic) {
                    let p = publisher(&t.topic);
                    let lossless = bus.lossless(&t.topic, p.map(|p| p.lossless));
                    let subs = bus.with_app_cursor(subscribers(&t.topic), lossless);
                    let topic = Topic::create(
                        &t.topic,
                        t.record_size,
                        p.and_then(|p| p.capacity),
                        lossless,
                        &subs,
                    )?;
                    bus.topics.insert(t.topic.clone(), Arc::new(topic));
                }
            }
        }
        Ok(bus)
    }

    /// Creates a ring for each topic of `l` not on the bus yet (a plugin
    /// added while others run). Only `l` uses such a topic, so its entry
    /// decides capacity and flow, and it is the only subscriber.
    pub fn add_missing(&mut self, l: &Loaded) -> io::Result<()> {
        let m = &l.manifest;
        for t in m.publish.iter().chain(&m.subscribe) {
            if self.topics.contains_key(&t.topic) {
                continue;
            }
            let p = m.publish.iter().find(|p| p.topic == t.topic);
            let subs: Vec<String> = if m.subscribe.iter().any(|s| s.topic == t.topic) {
                vec![m.name.clone()]
            } else {
                Vec::new()
            };
            let lossless = self.lossless(&t.topic, p.map(|p| p.lossless));
            let subs = self.with_app_cursor(subs, lossless);
            let topic = Topic::create(
                &t.topic,
                t.record_size,
                p.and_then(|p| p.capacity),
                lossless,
                &subs,
            )?;
            self.topics.insert(t.topic.clone(), Arc::new(topic));
        }
        Ok(())
    }

    /// The publishing plugin's choice, else the application's.
    fn lossless(&self, topic: &str, plugin: Option<bool>) -> bool {
        plugin.unwrap_or_else(|| self.app.lossless.iter().any(|t| t == topic))
    }

    /// Plugin subscribers, then the application's slot (if it has room).
    fn with_app_cursor(&self, mut subs: Vec<String>, lossless: bool) -> Vec<String> {
        if lossless && self.app.cursor {
            subs.push(APP_CURSOR.to_string());
        }
        subs
    }

    /// Frees every cursor slot `plugin` holds (it exited).
    pub fn release_cursors(&self, plugin: &str) {
        for t in self.topics.values() {
            if let Err(e) = t.release_cursor(plugin) {
                eprintln!("serveslotd: {plugin}: freeing cursor of {}: {e}", t.name);
            }
        }
    }

    /// Every topic, by name.
    pub fn topics(&self) -> impl Iterator<Item = &Topic> {
        self.topics.values().map(|t| &**t)
    }

    pub fn get(&self, name: &str) -> Option<&Topic> {
        self.topics.get(name).map(|t| &**t)
    }

    pub fn len(&self) -> usize {
        self.topics.len()
    }

    pub fn is_empty(&self) -> bool {
        self.topics.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(name: &str, kind: &str, topic: &str, extra: &str) -> Loaded {
        Loaded {
            file: format!("{name}/slot.toml").into(),
            manifest: crate::manifest::parse(
                std::path::Path::new("x"),
                &format!(
                    "name = \"{name}\"\nversion = \"1\"\nexec = \"x\"\n{kind} = [{{ topic = \"{topic}\", record_size = 64{extra} }}]\n"
                ),
            )
            .unwrap(),
        }
    }

    #[test]
    fn application_flow_marks_its_topics_and_keeps_a_reader_slot() {
        let plugins = [
            loaded("a", "subscribe", "app/in", ""),
            loaded("b", "publish", "b/out", ", lossless = true"),
            loaded("c", "publish", "c/out", ""),
        ];
        let app = AppFlow {
            cursor: true,
            // c decides c/out's flow: it publishes it.
            lossless: vec!["app/in".into(), "c/out".into()],
        };
        let mut bus = Bus::with_app(&plugins, app).unwrap();
        let t = bus.get("app/in").unwrap();
        assert!(t.lossless);
        // Plugin readers first, the application's slot after them.
        assert_eq!((t.cursors["a"], t.cursors[APP_CURSOR]), (0, 1));
        assert_eq!(bus.get("b/out").unwrap().cursors.get(APP_CURSOR), Some(&0));
        let c = bus.get("c/out").unwrap();
        assert!(!c.lossless && c.cursors.is_empty());
        // A plugin installed later gets the same treatment.
        bus.add_missing(&loaded("d", "publish", "d/out", ", lossless = true"))
            .unwrap();
        assert!(bus.get("d/out").unwrap().cursors.contains_key(APP_CURSOR));
        // serveslotd: no application, no slot.
        let plain = Bus::from_manifests(&plugins).unwrap();
        assert!(!plain.get("app/in").unwrap().lossless);
        assert!(plain.get("b/out").unwrap().cursors.is_empty());
    }

    #[test]
    fn readonly_fd_cannot_be_mapped_writable() {
        let t = Topic::create("x", 64, None, false, &[]).unwrap();
        assert!(
            serveslot_sdk::map::Mapping::new(t.ring_ro_fd(), t.ring_len as usize, true).is_err()
        );
        assert!(
            serveslot_sdk::map::Mapping::new(t.ring_ro_fd(), t.ring_len as usize, false).is_ok()
        );
        // Windows: a section's size is fixed at creation.
        #[cfg(unix)]
        assert!(
            rustix::fs::ftruncate(t.ring_fd(), 1).is_err(),
            "ring must be sealed"
        );
        // faz-8/06b: nor can the read-only fd be reopened for writing
        // through /proc (root bypasses file modes: checked unprivileged).
        #[cfg(target_os = "linux")]
        if !rustix::process::geteuid().is_root() {
            let path = format!(
                "/proc/self/fd/{}",
                std::os::fd::AsRawFd::as_raw_fd(&t.ring_ro_fd())
            );
            let e = rustix::fs::open(path, rustix::fs::OFlags::RDWR, rustix::fs::Mode::empty());
            assert!(e.is_err(), "read-only ring reopened for writing");
        }
    }

    #[test]
    fn publisher_capacity_sizes_the_ring() {
        let m = |name: &str, kind: &str, extra: &str| {
            crate::manifest::Loaded {
            file: format!("{name}/slot.toml").into(),
            manifest: crate::manifest::parse(
                std::path::Path::new("x"),
                &format!(
                    "name = \"{name}\"\nversion = \"1\"\nexec = \"x\"\n{kind} = [{{ topic = \"v\", record_size = 1048576{extra} }}]\n"
                ),
            )
            .unwrap(),
        }
        };
        // The subscriber is listed first; the publisher's capacity still wins.
        let bus = Bus::from_manifests(&[
            m("sub", "subscribe", ""),
            m("pub", "publish", ", capacity = 4"),
        ])
        .unwrap();
        let t = bus.get("v").unwrap();
        assert_eq!(t.capacity, 4);
        assert!(t.ring_len as usize >= layout::ring_len(1 << 20, 4));
    }
}
