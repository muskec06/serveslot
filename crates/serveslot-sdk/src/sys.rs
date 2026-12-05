//! Device ioctls (i2c-dev, gpio-cdev v2). Unsafe only at the fd boundary.

#![allow(unsafe_code)]

use std::io;
use std::os::fd::AsFd;

use rustix::ioctl::{opcode, IntegerSetter, Updater};

const I2C_SLAVE: u32 = 0x0703;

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

const GET_VALUES: u32 = opcode::read_write::<LineValues>(0xB4, 0x0E);
const SET_VALUES: u32 = opcode::read_write::<LineValues>(0xB4, 0x0F);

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
