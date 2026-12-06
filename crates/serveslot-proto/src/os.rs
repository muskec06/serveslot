//! The capability type of each platform under one set of names (faz-3/02a).
//!
//! A plugin's rights arrive as file descriptors on Unix and as handles on
//! Windows (D-034). Code that passes them around imports `OwnedFd`,
//! `BorrowedFd` and `AsFd` from here instead of `std::os::fd`: on Unix
//! these are the std types; on Windows they are `OwnedHandle`,
//! `BorrowedHandle<'_>` and a trait with the same `as_fd` method.

#[cfg(unix)]
pub use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};

#[cfg(windows)]
pub use self::windows::*;

#[cfg(windows)]
mod windows {
    pub use std::os::windows::io::{
        BorrowedHandle as BorrowedFd, FromRawHandle as FromRawFd, OwnedHandle as OwnedFd,
        RawHandle as RawFd,
    };

    /// `AsFd` under its Unix name: borrows the handle.
    pub trait AsFd {
        fn as_fd(&self) -> BorrowedFd<'_>;
    }

    impl<T: std::os::windows::io::AsHandle + ?Sized> AsFd for T {
        fn as_fd(&self) -> BorrowedFd<'_> {
            self.as_handle()
        }
    }

    /// `AsRawFd` under its Unix name: the raw handle value.
    pub trait AsRawFd {
        fn as_raw_fd(&self) -> RawFd;
    }

    impl<T: std::os::windows::io::AsRawHandle + ?Sized> AsRawFd for T {
        fn as_raw_fd(&self) -> RawFd {
            self.as_raw_handle()
        }
    }

    /// `IntoRawFd` under its Unix name.
    pub trait IntoRawFd {
        fn into_raw_fd(self) -> RawFd;
    }

    impl<T: std::os::windows::io::IntoRawHandle> IntoRawFd for T {
        fn into_raw_fd(self) -> RawFd {
            self.into_raw_handle()
        }
    }
}
