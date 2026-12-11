//! Device ioctls (i2c-dev, gpio-cdev v2). Unsafe only at the fd boundary (Linux);
//! on other systems the kernel backend reports `Unsupported` (the runtime's
//! fake devices still work).

#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(unix)]
pub use unix::*;

/// Byte I/O on device fds and one request/reply exchange with the runtime's
/// fake devices (one packet each way, `SOCK_SEQPACKET`).
#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::fd::AsFd;

    pub fn write(fd: impl AsFd, data: &[u8]) -> io::Result<usize> {
        Ok(rustix::io::write(fd, data)?)
    }

    pub fn read(fd: impl AsFd, buf: &mut [u8]) -> io::Result<usize> {
        Ok(rustix::io::read(fd, buf)?)
    }

    pub fn packet_call(fd: impl AsFd, req: &[u8], reply: &mut [u8]) -> io::Result<usize> {
        rustix::net::send(&fd, req, serveslot_proto::platform::SEND_FLAGS)?;
        let (n, _) = rustix::net::recv(&fd, reply, rustix::net::RecvFlags::empty())?;
        Ok(n)
    }
}

/// Windows: the fake devices' channel is a message-mode pipe
/// (`serveslot_proto::platform::packet_pair`): one write is one request,
/// one read one reply.
#[cfg(windows)]
pub use windows::*;

#[cfg(windows)]
mod windows {
    use std::io::{self, Read, Write};

    use serveslot_proto::os::AsFd;

    #[allow(unsafe_code)]
    fn file(fd: &impl AsFd) -> std::mem::ManuallyDrop<std::fs::File> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle};
        // SAFETY: FFI boundary; the handle stays owned by the caller (the
        // File is never dropped) and outlives this call.
        std::mem::ManuallyDrop::new(unsafe {
            std::fs::File::from_raw_handle(fd.as_fd().as_raw_handle())
        })
    }

    pub fn write(fd: impl AsFd, data: &[u8]) -> io::Result<usize> {
        file(&fd).write(data)
    }

    pub fn read(fd: impl AsFd, buf: &mut [u8]) -> io::Result<usize> {
        file(&fd).read(buf)
    }

    pub fn packet_call(fd: impl AsFd, req: &[u8], reply: &mut [u8]) -> io::Result<usize> {
        let mut f = file(&fd);
        if f.write(req)? != req.len() {
            return Err(io::Error::other("short packet write"));
        }
        f.read(reply)
    }
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod linux {

    use std::io;
    use std::os::fd::AsFd;

    use rustix::ioctl::{opcode, IntegerSetter, Updater};

    const I2C_SLAVE: rustix::ioctl::Opcode = 0x0703;

    /// Selects the I2C target address for following read/write calls.
    pub fn i2c_set_address(fd: impl AsFd, addr: u16) -> io::Result<()> {
        // SAFETY: I2C_SLAVE takes the address as a plain integer argument.
        unsafe {
            rustix::ioctl::ioctl(
                &fd,
                IntegerSetter::<I2C_SLAVE>::new_usize(usize::from(addr)),
            )?;
        }
        Ok(())
    }

    /// `struct gpio_v2_line_values`.
    #[repr(C)]
    #[derive(Default)]
    pub struct LineValues {
        pub bits: u64,
        pub mask: u64,
    }

    const GET_VALUES: rustix::ioctl::Opcode = opcode::read_write::<LineValues>(0xB4, 0x0E);
    const SET_VALUES: rustix::ioctl::Opcode = opcode::read_write::<LineValues>(0xB4, 0x0F);

    /// Reads the level of line `idx` of a gpio-cdev line request fd.
    pub fn gpio_get(fd: impl AsFd, idx: usize) -> io::Result<bool> {
        let mut v = LineValues {
            bits: 0,
            mask: 1 << idx,
        };
        // SAFETY: GET_VALUES reads and writes exactly one `gpio_v2_line_values`.
        unsafe { rustix::ioctl::ioctl(&fd, Updater::<GET_VALUES, LineValues>::new(&mut v))? };
        Ok(v.bits & (1 << idx) != 0)
    }

    /// Sets the level of line `idx` of a gpio-cdev line request fd.
    pub fn gpio_set(fd: impl AsFd, idx: usize, level: bool) -> io::Result<()> {
        let mut v = LineValues {
            bits: if level { 1 << idx } else { 0 },
            mask: 1 << idx,
        };
        // SAFETY: as in `gpio_get`.
        unsafe { rustix::ioctl::ioctl(&fd, Updater::<SET_VALUES, LineValues>::new(&mut v))? };
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
mod other {
    use std::io;

    use serveslot_proto::os::AsFd;

    fn unsupported<T>() -> io::Result<T> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "kernel devices (i2c-dev, gpio-cdev) are Linux only",
        ))
    }

    pub fn i2c_set_address(_fd: impl AsFd, _addr: u16) -> io::Result<()> {
        unsupported()
    }

    pub fn gpio_get(_fd: impl AsFd, _idx: usize) -> io::Result<bool> {
        unsupported()
    }

    pub fn gpio_set(_fd: impl AsFd, _idx: usize, _level: bool) -> io::Result<()> {
        unsupported()
    }
}

#[cfg(not(target_os = "linux"))]
pub use other::*;
