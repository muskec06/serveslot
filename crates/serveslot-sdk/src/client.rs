//! Connection to the runtime over the inherited control socket.

use serveslot_proto::os::OwnedFd;
use std::io;

use serveslot_proto::msg::{DeviceKind, Kind, Msg};
use serveslot_proto::{wire, CONTROL_FD_ENV, PROTOCOL_VERSION};

use crate::devices::{DeviceInfo, Gpio, I2c, Serial};
use crate::map::inherited_fd;
use crate::ring::{Publisher, Subscriber, TopicInfo};

/// A plugin's session with the runtime.
pub struct Client {
    sock: OwnedFd,
    name: String,
    devices: Vec<(DeviceInfo, Option<OwnedFd>)>,
}

impl Client {
    /// Connects using the socket named by `SERVESLOT_CONTROL_FD`. Call once.
    pub fn from_env() -> io::Result<Self> {
        let raw = std::env::var(CONTROL_FD_ENV)
            .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "not started by serveslotd"))?
            .parse::<i64>()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad control fd"))?;
        Self::from_fd(inherited_fd(raw)?)
    }

    /// Performs the version handshake on an already connected socket.
    pub fn from_fd(sock: OwnedFd) -> io::Result<Self> {
        wire::send(
            &sock,
            &Msg::Hello {
                version: PROTOCOL_VERSION,
            },
            &[],
        )?;
        match request_reply(&sock)? {
            (
                Msg::Welcome {
                    version,
                    name,
                    devices: count,
                },
                _,
            ) if version == PROTOCOL_VERSION => {
                let mut devices = Vec::new();
                for _ in 0..count {
                    match request_reply(&sock)? {
                        (
                            Msg::Device {
                                kind,
                                backend,
                                name,
                                items,
                            },
                            fds,
                        ) if fds.len() == 1 => {
                            let info = DeviceInfo {
                                kind,
                                backend,
                                name,
                                items,
                            };
                            devices.push((info, fds.into_iter().next()));
                        }
                        (other, _) => return Err(unexpected(other)),
                    }
                }
                Ok(Self {
                    sock,
                    name,
                    devices,
                })
            }
            (other, _) => Err(unexpected(other)),
        }
    }

    /// Plugin name as known to the runtime.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Devices granted by the runtime (from the manifest's `needs`).
    pub fn devices(&self) -> impl Iterator<Item = &DeviceInfo> {
        self.devices.iter().map(|(d, _)| d)
    }

    fn take(&mut self, kind: DeviceKind, name: &str) -> io::Result<(DeviceInfo, OwnedFd)> {
        for (info, fd) in &mut self.devices {
            if info.kind == kind && info.name == name {
                return fd.take().map(|fd| (info.clone(), fd)).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::AlreadyExists, "device already taken")
                });
            }
        }
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{kind:?} {name} is not declared in the manifest"),
        ))
    }

    /// The serial port declared as `path` (once).
    pub fn serial(&mut self, path: &str) -> io::Result<Serial> {
        Ok(Serial::new(self.take(DeviceKind::Serial, path)?.1))
    }

    /// The I2C bus `bus` (once).
    pub fn i2c(&mut self, bus: u32) -> io::Result<I2c> {
        let (info, fd) = self.take(DeviceKind::I2c, &format!("i2c-{bus}"))?;
        Ok(I2c::new(fd, &info))
    }

    /// The declared lines of GPIO chip `chip` (once).
    pub fn gpio(&mut self, chip: &str) -> io::Result<Gpio> {
        let (info, fd) = self.take(DeviceKind::Gpio, chip)?;
        Ok(Gpio::new(fd, &info))
    }

    pub fn publisher(&self, topic: &str) -> io::Result<Publisher> {
        let (ring, signal, info, _events) = self.open(Kind::Publish, topic)?;
        #[cfg(windows)]
        return Publisher::from_handles(ring, signal, _events, info);
        #[cfg(unix)]
        Publisher::from_fds(ring, signal, info)
    }

    pub fn subscriber(&self, topic: &str) -> io::Result<Subscriber> {
        let (ring, signal, info, _events) = self.open(Kind::Subscribe, topic)?;
        #[cfg(windows)]
        return Subscriber::from_handles(ring, signal, _events, info);
        #[cfg(unix)]
        Subscriber::from_fds(ring, signal, info)
    }

    /// The raw ring and signal page of a topic, for the hostile plugin of
    /// the attack tests (faz-8/03a): what a plugin can do to memory it was
    /// granted, without the SDK's rules. Not for plugins.
    #[doc(hidden)]
    #[cfg(unix)]
    pub fn open_raw(
        &self,
        publish: bool,
        topic: &str,
    ) -> io::Result<(OwnedFd, OwnedFd, TopicInfo)> {
        let kind = if publish {
            Kind::Publish
        } else {
            Kind::Subscribe
        };
        let (ring, signal, info, _) = self.open(kind, topic)?;
        Ok((ring, signal, info))
    }

    /// A TCP connection to `addr`, which must appear verbatim under
    /// `needs.connect` in the manifest. The runtime connects and hands
    /// over the socket; the plugin itself needs no network access.
    pub fn connect(&self, addr: &str) -> io::Result<std::net::TcpStream> {
        wire::send(&self.sock, &Msg::Connect { addr: addr.into() }, &[])?;
        match request_reply(&self.sock)? {
            #[cfg(unix)]
            (Msg::Connected { .. }, fds) if fds.len() == 1 => {
                Ok(std::net::TcpStream::from(fds.into_iter().next().unwrap()))
            }
            // A socket cannot travel as a duplicated handle; Windows needs
            // WSADuplicateSocketW (faz-3/02c, docs/plans/windows-kirilma.md).
            #[cfg(windows)]
            (Msg::Connected { .. }, _) => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "brokered connections are not available on Windows yet",
            )),
            (other, _) => Err(unexpected(other)),
        }
    }

    /// The topic's ring, signal page and info; on Windows also its two
    /// wake-up events (the runtime sends them after the signal page).
    fn open(&self, kind: Kind, topic: &str) -> io::Result<(OwnedFd, OwnedFd, TopicInfo, Events)> {
        wire::send(
            &self.sock,
            &Msg::Open {
                kind,
                topic: topic.into(),
            },
            &[],
        )?;
        match request_reply(&self.sock)? {
            (
                Msg::Granted {
                    record_size,
                    capacity,
                    ring_len,
                    signal_len,
                    flow,
                    ..
                },
                fds,
            ) if fds.len() == GRANTED_HANDLES => {
                let mut fds = fds.into_iter();
                let (ring, signal) = (fds.next().unwrap(), fds.next().unwrap());
                #[cfg(windows)]
                let events = [fds.next().unwrap(), fds.next().unwrap()];
                #[cfg(unix)]
                let events = ();
                let info = TopicInfo {
                    record_size,
                    capacity,
                    ring_len,
                    signal_len,
                    ..TopicInfo::default()
                }
                .with_flow(flow);
                Ok((ring, signal, info, events))
            }
            (other, _) => Err(unexpected(other)),
        }
    }
}

/// Handles in a `Granted` reply: ring and signal page, plus the notify and
/// release events on Windows.
#[cfg(unix)]
const GRANTED_HANDLES: usize = 2;
#[cfg(windows)]
const GRANTED_HANDLES: usize = 4;

#[cfg(unix)]
type Events = ();
#[cfg(windows)]
type Events = crate::ring::Events;

fn request_reply(sock: &OwnedFd) -> io::Result<(Msg, Vec<OwnedFd>)> {
    wire::recv(sock)?.ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "runtime closed"))
}

fn unexpected(m: Msg) -> io::Error {
    match m {
        Msg::Error { code, message } => match code {
            serveslot_proto::msg::ErrorCode::NotPermitted => {
                io::Error::new(io::ErrorKind::PermissionDenied, message)
            }
            serveslot_proto::msg::ErrorCode::UnknownTopic => {
                io::Error::new(io::ErrorKind::NotFound, message)
            }
            serveslot_proto::msg::ErrorCode::ConnectFailed => {
                io::Error::new(io::ErrorKind::ConnectionRefused, message)
            }
            _ => io::Error::other(format!("{code:?}: {message}")),
        },
        other => io::Error::other(format!("unexpected reply: {other:?}")),
    }
}
