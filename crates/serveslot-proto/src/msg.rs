//! Control messages. Encoding: `u32 length` (of the rest, little-endian),
//! `u8 tag`, then the fields; strings are `u16 length` + UTF-8.

use std::fmt;

/// Largest encoded message.
pub const MAX_FRAME: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Publish,
    Subscribe,
}

/// Kind of device handed to a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Serial,
    I2c,
    Gpio,
}

/// How the device fd must be driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// The real kernel interface (tty, i2c-dev, gpio-cdev line request).
    Kernel,
    /// The runtime's in-memory test double, spoken over a seqpacket socket
    /// (see [`crate::fake`]). Serial fakes are ptys and use `Kernel`.
    Fake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    BadMessage,
    VersionMismatch,
    NotPermitted,
    UnknownTopic,
    Internal,
    /// A declared network peer could not be reached.
    ConnectFailed,
    Other(u16),
}

impl ErrorCode {
    fn to_u16(self) -> u16 {
        match self {
            Self::BadMessage => 1,
            Self::VersionMismatch => 2,
            Self::NotPermitted => 3,
            Self::UnknownTopic => 4,
            Self::Internal => 5,
            Self::ConnectFailed => 6,
            Self::Other(v) => v,
        }
    }

    fn from_u16(v: u16) -> Self {
        match v {
            1 => Self::BadMessage,
            2 => Self::VersionMismatch,
            3 => Self::NotPermitted,
            4 => Self::UnknownTopic,
            5 => Self::Internal,
            6 => Self::ConnectFailed,
            v => Self::Other(v),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// Plugin → runtime, first message.
    Hello {
        version: u32,
    },
    /// Runtime → plugin, answer to `Hello`; `devices` [`Msg::Device`]
    /// messages follow.
    Welcome {
        version: u32,
        name: String,
        devices: u16,
    },
    /// Runtime → plugin, carries one fd: an opened device from the manifest.
    /// `name` is the serial path, `i2c-<bus>` or the gpio chip; `items` are
    /// the I2C addresses or GPIO line offsets (in order).
    Device {
        kind: DeviceKind,
        backend: Backend,
        name: String,
        items: Vec<u32>,
    },
    /// Plugin → runtime: open a topic for publishing or subscribing.
    Open {
        kind: Kind,
        topic: String,
    },
    /// Runtime → plugin, carries two fds: ring, signal.
    Granted {
        kind: Kind,
        topic: String,
        record_size: u32,
        capacity: u32,
        ring_len: u64,
        signal_len: u64,
        /// Protocol 4 only (absent for protocol 3 plugins): lossless topic
        /// and the subscriber's cursor slot in the signal page.
        flow: Option<Flow>,
    },
    /// Plugin → runtime: connect to a TCP peer declared under
    /// `needs.connect` (`host:port`, exactly as written there).
    Connect {
        addr: String,
    },
    /// Runtime → plugin, carries one fd: the connected TCP socket.
    Connected {
        addr: String,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError(pub &'static str);

/// Flow control of a granted topic (protocol 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flow {
    /// The publisher waits for the slowest subscriber instead of
    /// overwriting records it has not read.
    pub lossless: bool,
    /// The subscriber's slot in the signal page's cursor array, or
    /// [`Flow::NO_CURSOR`] (publishers, lossy topics, extra subscriptions).
    pub cursor: u32,
}

impl Flow {
    pub const NO_CURSOR: u32 = u32::MAX;
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "malformed message: {}", self.0)
    }
}

impl std::error::Error for DecodeError {}

const T_HELLO: u8 = 1;
const T_WELCOME: u8 = 2;
const T_OPEN: u8 = 3;
const T_GRANTED: u8 = 4;
const T_ERROR: u8 = 5;
const T_DEVICE: u8 = 6;
const T_CONNECT: u8 = 7;
const T_CONNECTED: u8 = 8;

struct Enc(Vec<u8>);

impl Enc {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        let b = &s.as_bytes()[..s.len().min(u16::MAX as usize)];
        self.u16(b.len() as u16);
        self.0.extend_from_slice(b);
    }
    fn u32s(&mut self, v: &[u32]) {
        let n = v.len().min(u16::MAX as usize);
        self.u16(n as u16);
        for x in &v[..n] {
            self.u32(*x);
        }
    }
    fn kind(&mut self, k: Kind) {
        self.u8(match k {
            Kind::Publish => 0,
            Kind::Subscribe => 1,
        });
    }
}

struct Dec<'a>(&'a [u8]);

impl<'a> Dec<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        if self.0.len() < n {
            return Err(DecodeError("truncated"));
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn str(&mut self) -> Result<String, DecodeError> {
        let n = self.u16()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| DecodeError("invalid UTF-8"))
    }
    fn u32s(&mut self) -> Result<Vec<u32>, DecodeError> {
        let n = self.u16()? as usize;
        (0..n).map(|_| self.u32()).collect()
    }
    fn kind(&mut self) -> Result<Kind, DecodeError> {
        match self.u8()? {
            0 => Ok(Kind::Publish),
            1 => Ok(Kind::Subscribe),
            _ => Err(DecodeError("unknown kind")),
        }
    }
}

impl Msg {
    /// Encodes with the length prefix.
    pub fn encode(&self) -> Vec<u8> {
        let mut e = Enc(vec![0; 4]);
        match self {
            Msg::Hello { version } => {
                e.u8(T_HELLO);
                e.u32(*version);
            }
            Msg::Welcome {
                version,
                name,
                devices,
            } => {
                e.u8(T_WELCOME);
                e.u32(*version);
                e.str(name);
                e.u16(*devices);
            }
            Msg::Device {
                kind,
                backend,
                name,
                items,
            } => {
                e.u8(T_DEVICE);
                e.u8(match kind {
                    DeviceKind::Serial => 0,
                    DeviceKind::I2c => 1,
                    DeviceKind::Gpio => 2,
                });
                e.u8(match backend {
                    Backend::Kernel => 0,
                    Backend::Fake => 1,
                });
                e.str(name);
                e.u32s(items);
            }
            Msg::Open { kind, topic } => {
                e.u8(T_OPEN);
                e.kind(*kind);
                e.str(topic);
            }
            Msg::Granted {
                kind,
                topic,
                record_size,
                capacity,
                ring_len,
                signal_len,
                flow,
            } => {
                e.u8(T_GRANTED);
                e.kind(*kind);
                e.str(topic);
                e.u32(*record_size);
                e.u32(*capacity);
                e.u64(*ring_len);
                e.u64(*signal_len);
                if let Some(f) = flow {
                    e.u32(u32::from(f.lossless));
                    e.u32(f.cursor);
                }
            }
            Msg::Connect { addr } => {
                e.u8(T_CONNECT);
                e.str(addr);
            }
            Msg::Connected { addr } => {
                e.u8(T_CONNECTED);
                e.str(addr);
            }
            Msg::Error { code, message } => {
                e.u8(T_ERROR);
                e.u16(code.to_u16());
                e.str(message);
            }
        }
        let len = (e.0.len() - 4) as u32;
        e.0[..4].copy_from_slice(&len.to_le_bytes());
        e.0
    }

    /// Decodes one complete frame (length prefix included).
    pub fn decode(frame: &[u8]) -> Result<Msg, DecodeError> {
        let mut d = Dec(frame);
        let len = d.u32()? as usize;
        if len != d.0.len() {
            return Err(DecodeError("length prefix does not match frame"));
        }
        let msg = match d.u8()? {
            T_HELLO => Msg::Hello { version: d.u32()? },
            T_WELCOME => Msg::Welcome {
                version: d.u32()?,
                name: d.str()?,
                devices: d.u16()?,
            },
            T_DEVICE => Msg::Device {
                kind: match d.u8()? {
                    0 => DeviceKind::Serial,
                    1 => DeviceKind::I2c,
                    2 => DeviceKind::Gpio,
                    _ => return Err(DecodeError("unknown device kind")),
                },
                backend: match d.u8()? {
                    0 => Backend::Kernel,
                    1 => Backend::Fake,
                    _ => return Err(DecodeError("unknown backend")),
                },
                name: d.str()?,
                items: d.u32s()?,
            },
            T_OPEN => Msg::Open {
                kind: d.kind()?,
                topic: d.str()?,
            },
            T_GRANTED => Msg::Granted {
                kind: d.kind()?,
                topic: d.str()?,
                record_size: d.u32()?,
                capacity: d.u32()?,
                ring_len: d.u64()?,
                signal_len: d.u64()?,
                flow: if d.0.is_empty() {
                    None
                } else {
                    Some(Flow {
                        lossless: d.u32()? & 1 == 1,
                        cursor: d.u32()?,
                    })
                },
            },
            T_CONNECT => Msg::Connect { addr: d.str()? },
            T_CONNECTED => Msg::Connected { addr: d.str()? },
            T_ERROR => Msg::Error {
                code: ErrorCode::from_u16(d.u16()?),
                message: d.str()?,
            },
            _ => return Err(DecodeError("unknown message tag")),
        };
        if !d.0.is_empty() {
            return Err(DecodeError("trailing bytes"));
        }
        Ok(msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Msg> {
        vec![
            Msg::Hello { version: 1 },
            Msg::Welcome {
                version: 1,
                name: "meter".into(),
                devices: 2,
            },
            Msg::Device {
                kind: DeviceKind::Gpio,
                backend: Backend::Fake,
                name: "gpiochip0".into(),
                items: vec![17, 27],
            },
            Msg::Open {
                kind: Kind::Subscribe,
                topic: "a/b".into(),
            },
            Msg::Granted {
                kind: Kind::Publish,
                topic: "a/b".into(),
                record_size: 64,
                capacity: 128,
                ring_len: 8192,
                signal_len: 64,
                flow: None,
            },
            Msg::Granted {
                kind: Kind::Subscribe,
                topic: "a/b".into(),
                record_size: 64,
                capacity: 128,
                ring_len: 8192,
                signal_len: 4096,
                flow: Some(Flow {
                    lossless: true,
                    cursor: 3,
                }),
            },
            Msg::Connect {
                addr: "broker:1883".into(),
            },
            Msg::Connected {
                addr: "broker:1883".into(),
            },
            Msg::Error {
                code: ErrorCode::ConnectFailed,
                message: "no".into(),
            },
        ]
    }

    #[test]
    fn roundtrip() {
        for m in all() {
            let b = m.encode();
            assert!(b.len() <= MAX_FRAME);
            assert_eq!(Msg::decode(&b).unwrap(), m);
        }
    }

    #[test]
    fn rejects_bad_frames() {
        let b = Msg::Hello { version: 1 }.encode();
        assert!(Msg::decode(&b[..b.len() - 1]).is_err());
        let mut extra = b.clone();
        extra.push(0);
        assert!(Msg::decode(&extra).is_err());
        assert!(Msg::decode(&[1, 0, 0, 0, 99]).is_err());
        assert!(Msg::decode(&[]).is_err());
    }
    /// Small deterministic PRNG (xorshift64*), so a failure reproduces.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }

        fn bytes(&mut self, max: usize) -> Vec<u8> {
            let n = self.below(max + 1);
            (0..n).map(|_| self.next() as u8).collect()
        }

        /// Flips, replaces, inserts, removes or truncates a few bytes.
        fn mutate(&mut self, mut v: Vec<u8>) -> Vec<u8> {
            for _ in 0..1 + self.below(4) {
                let i = self.below(v.len());
                match self.below(6) {
                    0 if !v.is_empty() => v[i] ^= 1 << self.below(8),
                    1 if !v.is_empty() => v[i] = self.next() as u8,
                    2 if !v.is_empty() => v[i] = [0, 0x7f, 0x80, 0xff][self.below(4)],
                    3 => v.insert(i, self.next() as u8),
                    4 if !v.is_empty() => {
                        v.remove(i);
                    }
                    _ => v.truncate(i),
                }
            }
            v
        }
    }

    /// Iterations per fuzz test; `SERVESLOT_FUZZ_ITERS` raises it for long runs.
    fn iters(default: usize) -> usize {
        std::env::var("SERVESLOT_FUZZ_ITERS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    }

    #[test]
    fn fuzz_decode_never_panics_and_roundtrips() {
        let mut r = Rng(0x5eed_0001);
        let samples: Vec<Vec<u8>> = all().iter().map(Msg::encode).collect();
        for _ in 0..iters(50_000) {
            let mut b = if r.below(4) == 0 {
                r.bytes(64)
            } else {
                {
                    let i = r.below(samples.len());
                    r.mutate(samples[i].clone())
                }
            };
            // Keep the length prefix right half the time, to get past it.
            if b.len() >= 4 && r.below(2) == 0 {
                let n = (b.len() - 4) as u32;
                b[..4].copy_from_slice(&n.to_le_bytes());
            }
            if let Ok(m) = Msg::decode(&b) {
                assert_eq!(Msg::decode(&m.encode()), Ok(m), "{b:?}");
            }
        }
    }
}
