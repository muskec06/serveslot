//! Device handles built on the fds the runtime passes at handshake.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

use serveslot_proto::fake::*;
use serveslot_proto::msg::{Backend, DeviceKind};

use crate::sys;

/// What the runtime granted, as announced in the handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub kind: DeviceKind,
    pub backend: Backend,
    /// Serial path, `i2c-<bus>` or gpio chip name.
    pub name: String,
    /// I2C addresses or GPIO line offsets.
    pub items: Vec<u32>,
}

/// A serial port (raw mode, baud set by the runtime).
pub struct Serial(File);

impl Serial {
    pub(crate) fn new(fd: OwnedFd) -> Self {
        Self(File::from(fd))
    }
}

impl Read for Serial {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for Serial {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl AsFd for Serial {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

fn fake_call(fd: &OwnedFd, req: &[u8], reply: &mut [u8]) -> io::Result<usize> {
    rustix::net::send(fd, req, serveslot_proto::platform::SEND_FLAGS)?;
    let (n, _) = rustix::net::recv(fd, &mut *reply, rustix::net::RecvFlags::empty())?;
    match reply.first() {
        _ if n == 0 => Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "runtime closed",
        )),
        Some(&STATUS_OK) => Ok(n),
        Some(&STATUS_DENIED) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "not declared in the manifest",
        )),
        Some(&STATUS_NACK) => Err(io::Error::other("no acknowledge from device")),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "bad request")),
    }
}

/// An I2C bus, limited to the addresses in the manifest.
pub struct I2c {
    fd: OwnedFd,
    backend: Backend,
    addresses: Vec<u16>,
}

impl I2c {
    pub(crate) fn new(fd: OwnedFd, info: &DeviceInfo) -> Self {
        Self {
            fd,
            backend: info.backend,
            addresses: info.items.iter().map(|a| *a as u16).collect(),
        }
    }

    pub fn addresses(&self) -> &[u16] {
        &self.addresses
    }

    fn fake(&self, op: u8, addr: u16, len: usize, data: &[u8], out: &mut [u8]) -> io::Result<()> {
        if data.len() > MAX_DATA || len > MAX_DATA {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "transfer too long",
            ));
        }
        let mut req = vec![op];
        req.extend_from_slice(&addr.to_le_bytes());
        req.extend_from_slice(&(len as u16).to_le_bytes());
        req.extend_from_slice(data);
        let mut reply = [0u8; 1 + MAX_DATA];
        let n = fake_call(&self.fd, &req, &mut reply)?;
        let got = &reply[1..n];
        let k = got.len().min(out.len());
        out[..k].copy_from_slice(&got[..k]);
        Ok(())
    }

    /// Writes `data` to the device at `addr`.
    pub fn write(&mut self, addr: u16, data: &[u8]) -> io::Result<()> {
        match self.backend {
            Backend::Fake => self.fake(OP_I2C_WRITE, addr, data.len(), data, &mut []),
            Backend::Kernel => {
                self.check(addr)?;
                sys::i2c_set_address(&self.fd, addr)?;
                rustix::io::write(&self.fd, data)?;
                Ok(())
            }
        }
    }

    /// Reads `buf.len()` bytes from the device at `addr`.
    pub fn read(&mut self, addr: u16, buf: &mut [u8]) -> io::Result<()> {
        match self.backend {
            Backend::Fake => self.fake(OP_I2C_READ, addr, buf.len(), &[], buf),
            Backend::Kernel => {
                self.check(addr)?;
                sys::i2c_set_address(&self.fd, addr)?;
                rustix::io::read(&self.fd, buf)?;
                Ok(())
            }
        }
    }

    /// Writes then reads (e.g. register address, then its value).
    pub fn write_read(&mut self, addr: u16, w: &[u8], r: &mut [u8]) -> io::Result<()> {
        self.write(addr, w)?;
        self.read(addr, r)
    }

    fn check(&self, addr: u16) -> io::Result<()> {
        // The kernel cannot restrict i2c-dev by address; the SDK refuses
        // undeclared addresses so honest plugins fail early (see D-022).
        if self.addresses.contains(&addr) {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "not declared in the manifest",
            ))
        }
    }
}

/// GPIO lines of one chip, as declared in the manifest.
pub struct Gpio {
    fd: OwnedFd,
    backend: Backend,
    lines: Vec<u32>,
}

impl Gpio {
    pub(crate) fn new(fd: OwnedFd, info: &DeviceInfo) -> Self {
        Self {
            fd,
            backend: info.backend,
            lines: info.items.clone(),
        }
    }

    pub fn lines(&self) -> &[u32] {
        &self.lines
    }

    fn index(&self, line: u32) -> io::Result<usize> {
        self.lines.iter().position(|l| *l == line).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "line not declared in the manifest",
            )
        })
    }

    pub fn get(&self, line: u32) -> io::Result<bool> {
        let idx = self.index(line)?;
        match self.backend {
            Backend::Kernel => sys::gpio_get(&self.fd, idx),
            Backend::Fake => {
                let mut reply = [0u8; 2];
                let mut req = vec![OP_GPIO_GET];
                req.extend_from_slice(&(idx as u16).to_le_bytes());
                req.push(0);
                fake_call(&self.fd, &req, &mut reply)?;
                Ok(reply[1] != 0)
            }
        }
    }

    pub fn set(&self, line: u32, level: bool) -> io::Result<()> {
        let idx = self.index(line)?;
        match self.backend {
            Backend::Kernel => sys::gpio_set(&self.fd, idx, level),
            Backend::Fake => {
                let mut req = vec![OP_GPIO_SET];
                req.extend_from_slice(&(idx as u16).to_le_bytes());
                req.push(u8::from(level));
                fake_call(&self.fd, &req, &mut [0u8; 1]).map(|_| ())
            }
        }
    }
}
