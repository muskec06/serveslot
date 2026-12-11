//! Device capabilities: the runtime opens what a manifest declares and hands
//! the plugin a file descriptor; the plugin never opens device paths itself.
//!
//! [`KernelDevices`] opens real devices (tty, i2c-dev, gpio-cdev line
//! requests). [`FakeDevices`] serves tests and boards without hardware:
//! serial ports are pty pairs, I2C and GPIO are in-memory doubles spoken
//! over a seqpacket socket (packet format in `serveslot_proto::fake`).

use std::collections::BTreeMap;
use std::ffi::CString;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serveslot_proto::fake::*;
use serveslot_proto::msg::{Backend, DeviceKind};
use serveslot_proto::os::OwnedFd;

use crate::manifest::{Direction, Gpio, I2c, Needs, Serial};

/// A device opened for one plugin instance.
#[derive(Debug)]
pub struct Opened {
    pub kind: DeviceKind,
    pub backend: Backend,
    pub name: String,
    pub items: Vec<u32>,
    pub fd: OwnedFd,
}

/// Opens devices on behalf of plugins.
pub trait DeviceProvider: Send + Sync {
    fn open_serial(&self, s: &Serial) -> io::Result<Opened>;
    fn open_i2c(&self, b: &I2c) -> io::Result<Opened>;
    fn open_gpio(&self, g: &Gpio) -> io::Result<Opened>;
}

fn ctx(what: String) -> impl FnOnce(io::Error) -> io::Error {
    move |e| io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// Opens everything in `needs`, in manifest order.
pub fn open_all(p: &dyn DeviceProvider, needs: &Needs) -> io::Result<Vec<Opened>> {
    let mut out = Vec::new();
    for s in &needs.serial {
        out.push(
            p.open_serial(s)
                .map_err(ctx(format!("serial {}", s.path)))?,
        );
    }
    for b in &needs.i2c {
        out.push(p.open_i2c(b).map_err(ctx(format!("i2c bus {}", b.bus)))?);
    }
    for g in &needs.gpio {
        out.push(p.open_gpio(g).map_err(ctx(format!("gpio {}", g.chip)))?);
    }
    Ok(out)
}

pub use sys::configure_tty;
use sys::{exclusive, open_pty, open_rw, packet_pair, packet_recv, packet_send};

/// The few device primitives that differ between systems.
#[cfg(unix)]
mod sys {
    use std::ffi::{CStr, CString};
    use std::io;
    use std::os::fd::{AsFd, OwnedFd};

    use rustix::fs::{Mode, OFlags};

    /// Raw mode at `baud`.
    pub fn configure_tty(fd: impl AsFd, baud: u32) -> io::Result<()> {
        let mut t = rustix::termios::tcgetattr(&fd)?;
        t.make_raw();
        t.set_speed(baud)?;
        rustix::termios::tcsetattr(&fd, rustix::termios::OptionalActions::Now, &t)?;
        Ok(())
    }

    pub fn open_rw(path: &str) -> io::Result<OwnedFd> {
        open_c(path)
    }

    fn open_c(path: impl rustix::path::Arg) -> io::Result<OwnedFd> {
        Ok(rustix::fs::open(
            path,
            OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )?)
    }

    /// Opens the slave side of a fake serial port.
    pub fn open_slave(path: &CStr) -> io::Result<OwnedFd> {
        open_c(path)
    }

    /// No other process may open the port while the plugin holds it.
    pub fn exclusive(fd: impl AsFd) -> io::Result<()> {
        Ok(rustix::termios::ioctl_tiocexcl(&fd)?)
    }

    /// A pty pair: (master, slave path).
    pub fn open_pty() -> io::Result<(OwnedFd, CString)> {
        use rustix::pty::{grantpt, openpt, ptsname, unlockpt, OpenptFlags};
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
        serveslot_proto::platform::set_cloexec(&master)?;
        grantpt(&master)?;
        unlockpt(&master)?;
        let slave = ptsname(&master, Vec::new())?;
        Ok((master, slave))
    }

    /// A channel keeping packet boundaries (the fake devices' requests).
    pub fn packet_pair() -> io::Result<(OwnedFd, OwnedFd)> {
        serveslot_proto::wire::pair()
    }

    pub fn packet_recv(fd: impl AsFd, buf: &mut [u8]) -> io::Result<usize> {
        Ok(rustix::net::recv(&fd, buf, rustix::net::RecvFlags::empty())?.0)
    }

    pub fn packet_send(fd: impl AsFd, buf: &[u8]) -> io::Result<()> {
        rustix::net::send(&fd, buf, serveslot_proto::platform::SEND_FLAGS)?;
        Ok(())
    }
}

/// Windows (faz-3/02c): fake I2C/GPIO over a message-mode pipe; serial
/// ports are not supported yet (COM ports: later step), nor fake ones (no
/// pty).
#[cfg(windows)]
mod sys {
    use std::ffi::{CStr, CString};
    use std::io::{self, Read, Write};

    use serveslot_proto::os::{AsFd, OwnedFd};

    fn unsupported<T>(what: &str) -> io::Result<T> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("{what} is not supported on Windows yet"),
        ))
    }

    pub fn configure_tty(_fd: impl AsFd, _baud: u32) -> io::Result<()> {
        unsupported("serial port setup")
    }

    pub fn open_rw(path: &str) -> io::Result<OwnedFd> {
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)?;
        Ok(OwnedFd::from(f))
    }

    pub fn open_slave(_path: &CStr) -> io::Result<OwnedFd> {
        unsupported("a fake serial port")
    }

    pub fn exclusive(_fd: impl AsFd) -> io::Result<()> {
        Ok(())
    }

    pub fn open_pty() -> io::Result<(OwnedFd, CString)> {
        unsupported("a fake serial port")
    }

    pub fn packet_pair() -> io::Result<(OwnedFd, OwnedFd)> {
        serveslot_proto::platform::packet_pair()
    }

    #[allow(unsafe_code)]
    fn file(fd: &impl AsFd) -> std::mem::ManuallyDrop<std::fs::File> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle};
        // SAFETY: FFI boundary; the handle stays owned by the caller (the
        // File is never dropped) and outlives this call.
        std::mem::ManuallyDrop::new(unsafe {
            std::fs::File::from_raw_handle(fd.as_fd().as_raw_handle())
        })
    }

    pub fn packet_recv(fd: impl AsFd, buf: &mut [u8]) -> io::Result<usize> {
        file(&fd).read(buf)
    }

    pub fn packet_send(fd: impl AsFd, buf: &[u8]) -> io::Result<()> {
        if file(&fd).write(buf)? != buf.len() {
            return Err(io::Error::other("short packet write"));
        }
        Ok(())
    }
}

/// Real hardware.
pub struct KernelDevices;

impl DeviceProvider for KernelDevices {
    fn open_serial(&self, s: &Serial) -> io::Result<Opened> {
        let fd = open_rw(&s.path)?;
        configure_tty(&fd, s.baud)?;
        exclusive(&fd)?;
        Ok(Opened {
            kind: DeviceKind::Serial,
            backend: Backend::Kernel,
            name: s.path.clone(),
            items: vec![],
            fd,
        })
    }

    fn open_i2c(&self, b: &I2c) -> io::Result<Opened> {
        // i2c-dev grants the whole bus; the declared addresses are checked
        // for conflicts but not enforced by the kernel (D-022).
        let fd = open_rw(&format!("/dev/i2c-{}", b.bus))?;
        Ok(Opened {
            kind: DeviceKind::I2c,
            backend: Backend::Kernel,
            name: format!("i2c-{}", b.bus),
            items: b.addresses.iter().map(|a| u32::from(*a)).collect(),
            fd,
        })
    }

    fn open_gpio(&self, g: &Gpio) -> io::Result<Opened> {
        let chip = open_rw(&format!("/dev/{}", g.chip))?;
        // The line request fd controls only these lines.
        let fd = gpio_cdev::request_lines(&chip, &g.lines, g.direction == Direction::Output)?;
        Ok(Opened {
            kind: DeviceKind::Gpio,
            backend: Backend::Kernel,
            name: g.chip.clone(),
            items: g.lines.clone(),
            fd,
        })
    }
}

/// gpio-cdev v2 uAPI (linux/gpio.h). Not exercised in CI (no GPIO chip);
/// verified on a board in phase 1.
#[allow(unsafe_code)]
#[cfg(target_os = "linux")]
mod gpio_cdev {
    use std::io;
    use std::os::fd::{AsFd, FromRawFd, OwnedFd};

    use rustix::ioctl::{opcode, Updater};

    const MAX_LINES: usize = 64;
    const FLAG_INPUT: u64 = 1 << 2;
    const FLAG_OUTPUT: u64 = 1 << 3;

    #[repr(C)]
    struct LineAttribute {
        id: u32,
        padding: u32,
        value: u64,
    }

    #[repr(C)]
    struct ConfigAttribute {
        attr: LineAttribute,
        mask: u64,
    }

    #[repr(C)]
    struct LineConfig {
        flags: u64,
        num_attrs: u32,
        padding: [u32; 5],
        attrs: [ConfigAttribute; 10],
    }

    #[repr(C)]
    pub struct LineRequest {
        offsets: [u32; MAX_LINES],
        consumer: [u8; 32],
        config: LineConfig,
        num_lines: u32,
        event_buffer_size: u32,
        padding: [u32; 5],
        fd: i32,
    }

    const _: () = assert!(std::mem::size_of::<LineRequest>() == 592);

    const GET_LINE: rustix::ioctl::Opcode = opcode::read_write::<LineRequest>(0xB4, 0x07);

    pub fn request_lines(chip: impl AsFd, lines: &[u32], output: bool) -> io::Result<OwnedFd> {
        if lines.is_empty() || lines.len() > MAX_LINES {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "1..=64 lines"));
        }
        // SAFETY: all-zero is a valid value for this plain C struct.
        let mut req: LineRequest = unsafe { std::mem::zeroed() };
        req.offsets[..lines.len()].copy_from_slice(lines);
        req.consumer[..8].copy_from_slice(b"serveslot");
        req.config.flags = if output { FLAG_OUTPUT } else { FLAG_INPUT };
        req.num_lines = lines.len() as u32;
        // SAFETY: GET_LINE reads and writes exactly a `gpio_v2_line_request`,
        // whose layout `LineRequest` mirrors (size asserted above).
        unsafe { rustix::ioctl::ioctl(&chip, Updater::<GET_LINE, LineRequest>::new(&mut req))? };
        if req.fd < 0 {
            return Err(io::Error::other("kernel returned no line fd"));
        }
        // SAFETY: on success the kernel stores a new fd that we now own.
        Ok(unsafe { OwnedFd::from_raw_fd(req.fd) })
    }
}

/// GPIO character devices are a Linux interface; elsewhere a declared GPIO
/// is refused when the plugin starts.
#[cfg(not(target_os = "linux"))]
mod gpio_cdev {
    use std::io;

    use serveslot_proto::os::{AsFd, OwnedFd};

    pub fn request_lines(_chip: impl AsFd, _lines: &[u32], _output: bool) -> io::Result<OwnedFd> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "GPIO character devices need Linux",
        ))
    }
}

#[derive(Default)]
struct FakeState {
    /// Declared serial path -> (pty master, pty slave path).
    serial: BTreeMap<String, (OwnedFd, CString)>,
    /// (bus, address) -> 256 registers and the register pointer.
    i2c: BTreeMap<(u32, u16), ([u8; 256], u8)>,
    /// (chip, line) -> level.
    gpio: BTreeMap<(String, u32), bool>,
}

/// In-memory devices for tests and hardware-less runs.
#[derive(Clone, Default)]
pub struct FakeDevices {
    state: Arc<Mutex<FakeState>>,
}

impl FakeDevices {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a fake serial port for `path`; returns the pty master
    /// (the "other end of the cable").
    pub fn add_serial(&self, path: &str) -> io::Result<OwnedFd> {
        let (master, slave) = open_pty()?;
        let mine = master.try_clone()?;
        self.lock().serial.insert(path.into(), (master, slave));
        Ok(mine)
    }

    /// The real pty path behind a fake serial port.
    pub fn serial_slave_path(&self, path: &str) -> Option<PathBuf> {
        let st = self.lock();
        let (_, slave) = st.serial.get(path)?;
        Some(PathBuf::from(slave.to_str().ok()?))
    }

    /// Puts a chip with 256 zeroed registers at `addr` on `bus`.
    pub fn add_i2c_chip(&self, bus: u32, addr: u16) {
        self.lock().i2c.insert((bus, addr), ([0; 256], 0));
    }

    pub fn i2c_reg(&self, bus: u32, addr: u16, reg: u8) -> Option<u8> {
        self.lock().i2c.get(&(bus, addr)).map(|c| c.0[reg as usize])
    }

    pub fn gpio(&self, chip: &str, line: u32) -> bool {
        self.lock()
            .gpio
            .get(&(chip.into(), line))
            .copied()
            .unwrap_or(false)
    }

    pub fn set_gpio(&self, chip: &str, line: u32, level: bool) {
        self.lock().gpio.insert((chip.into(), line), level);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn serve(
        &self,
        name: String,
        handler: impl FnMut(&FakeDevices, &[u8]) -> Vec<u8> + Send + 'static,
    ) -> io::Result<OwnedFd> {
        let (rt, plugin) = packet_pair()?;
        let me = self.clone();
        let mut handler = handler;
        std::thread::Builder::new()
            .name(format!("fake-{name}"))
            .stack_size(64 * 1024)
            .spawn(move || {
                let mut buf = [0u8; 8 + MAX_DATA];
                while let Ok(n) = packet_recv(&rt, &mut buf) {
                    if n == 0 {
                        return;
                    }
                    let reply = handler(&me, &buf[..n]);
                    if packet_send(&rt, &reply).is_err() {
                        return;
                    }
                }
            })?;
        Ok(plugin)
    }
}

fn i2c_request(fake: &FakeDevices, bus: u32, allowed: &[u16], req: &[u8]) -> Vec<u8> {
    if req.len() < 5 {
        return vec![STATUS_BAD_REQUEST];
    }
    let (op, addr) = (req[0], u16::from_le_bytes([req[1], req[2]]));
    let len = u16::from_le_bytes([req[3], req[4]]) as usize;
    if !allowed.contains(&addr) {
        return vec![STATUS_DENIED];
    }
    let mut st = fake.lock();
    let Some((regs, ptr)) = st.i2c.get_mut(&(bus, addr)) else {
        return vec![STATUS_NACK];
    };
    match op {
        // Register-pointer device: first byte selects the register,
        // the rest is written from there on (auto-increment).
        OP_I2C_WRITE => {
            let data = &req[5..];
            if let Some((&reg, rest)) = data.split_first() {
                *ptr = reg;
                for b in rest {
                    regs[*ptr as usize] = *b;
                    *ptr = ptr.wrapping_add(1);
                }
            }
            vec![STATUS_OK]
        }
        OP_I2C_READ if len <= MAX_DATA => {
            let mut out = vec![STATUS_OK];
            for _ in 0..len {
                out.push(regs[*ptr as usize]);
                *ptr = ptr.wrapping_add(1);
            }
            out
        }
        _ => vec![STATUS_BAD_REQUEST],
    }
}

fn gpio_request(
    fake: &FakeDevices,
    chip: &str,
    lines: &[u32],
    output: bool,
    req: &[u8],
) -> Vec<u8> {
    if req.len() < 4 {
        return vec![STATUS_BAD_REQUEST];
    }
    let idx = u16::from_le_bytes([req[1], req[2]]) as usize;
    let Some(&line) = lines.get(idx) else {
        return vec![STATUS_DENIED];
    };
    match req[0] {
        OP_GPIO_GET => vec![STATUS_OK, u8::from(fake.gpio(chip, line))],
        OP_GPIO_SET if output => {
            fake.set_gpio(chip, line, req[3] != 0);
            vec![STATUS_OK]
        }
        OP_GPIO_SET => vec![STATUS_DENIED],
        _ => vec![STATUS_BAD_REQUEST],
    }
}

impl DeviceProvider for FakeDevices {
    fn open_serial(&self, s: &Serial) -> io::Result<Opened> {
        let slave = {
            let st = self.lock();
            let (_, slave) = st.serial.get(&s.path).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "no such fake serial port")
            })?;
            slave.clone()
        };
        let fd = sys::open_slave(slave.as_c_str())?;
        configure_tty(&fd, s.baud)?;
        Ok(Opened {
            kind: DeviceKind::Serial,
            backend: Backend::Kernel,
            name: s.path.clone(),
            items: vec![],
            fd,
        })
    }

    fn open_i2c(&self, b: &I2c) -> io::Result<Opened> {
        let (bus, allowed) = (b.bus, b.addresses.clone());
        let fd = self.serve(format!("i2c-{bus}"), move |f, req| {
            i2c_request(f, bus, &allowed, req)
        })?;
        Ok(Opened {
            kind: DeviceKind::I2c,
            backend: Backend::Fake,
            name: format!("i2c-{}", b.bus),
            items: b.addresses.iter().map(|a| u32::from(*a)).collect(),
            fd,
        })
    }

    fn open_gpio(&self, g: &Gpio) -> io::Result<Opened> {
        let (chip, lines, output) = (
            g.chip.clone(),
            g.lines.clone(),
            g.direction == Direction::Output,
        );
        let fd = self.serve(chip.clone(), move |f, req| {
            gpio_request(f, &chip, &lines, output, req)
        })?;
        Ok(Opened {
            kind: DeviceKind::Gpio,
            backend: Backend::Fake,
            name: g.chip.clone(),
            items: g.lines.clone(),
            fd,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn kernel_serial_on_pty_is_raw_at_requested_baud() {
        let fake = FakeDevices::new();
        fake.add_serial("/dev/ttyX").unwrap();
        let path = fake.serial_slave_path("/dev/ttyX").unwrap();
        let s = Serial {
            path: path.to_str().unwrap().into(),
            baud: 19200,
        };
        let o = KernelDevices.open_serial(&s).unwrap();
        let t = rustix::termios::tcgetattr(&o.fd).unwrap();
        assert_eq!(t.output_speed(), 19200);
        assert!(!t.local_modes.contains(rustix::termios::LocalModes::ICANON));
    }

    #[test]
    fn fake_i2c_enforces_addresses() {
        let fake = FakeDevices::new();
        fake.add_i2c_chip(1, 0x48);
        let req = |addr: u16, op: u8, data: &[u8]| {
            let mut r = vec![op];
            r.extend_from_slice(&addr.to_le_bytes());
            r.extend_from_slice(&(data.len() as u16).to_le_bytes());
            r.extend_from_slice(data);
            r
        };
        assert_eq!(
            i2c_request(&fake, 1, &[0x48], &req(0x48, OP_I2C_WRITE, &[5, 7])),
            [0]
        );
        assert_eq!(fake.i2c_reg(1, 0x48, 5), Some(7));
        assert_eq!(
            i2c_request(&fake, 1, &[0x48], &req(0x49, OP_I2C_WRITE, &[1])),
            [STATUS_DENIED]
        );
        assert_eq!(
            i2c_request(&fake, 1, &[0x49], &req(0x49, OP_I2C_WRITE, &[1])),
            [STATUS_NACK]
        );
    }
}
