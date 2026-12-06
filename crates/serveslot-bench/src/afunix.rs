//! AF_UNIX stream sockets on Windows (Winsock, Windows 10 1803 and later;
//! std has none there). The consumer listens on a path in the temp
//! folder, the producer connects to it: Winsock sockets are not handed
//! down by handle inheritance reliably, so the child gets the path.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use windows_sys::Win32::Networking::WinSock::{
    accept, bind, closesocket, connect, listen, recv, send, socket, WSAStartup, AF_UNIX,
    INVALID_SOCKET, SOCKADDR, SOCKADDR_UN, SOCKET, SOCKET_ERROR, SOCK_STREAM, WSADATA,
};

pub struct UnixSock(SOCKET);

#[allow(unsafe_code)]
fn startup() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: FFI boundary; a zeroed WSADATA the call fills in.
        let mut d: WSADATA = unsafe { std::mem::zeroed() };
        // SAFETY: as above; Winsock 2.2. Reference counted, never cleaned up.
        unsafe { WSAStartup(0x0202, &mut d) };
    });
}

fn check(r: i32) -> io::Result<i32> {
    if r == SOCKET_ERROR {
        Err(io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

fn addr(path: &Path) -> io::Result<SOCKADDR_UN> {
    let bytes = path.to_str().ok_or(io::ErrorKind::InvalidInput)?.as_bytes();
    let mut a = SOCKADDR_UN {
        sun_family: AF_UNIX,
        sun_path: [0; 108],
    };
    if bytes.len() >= a.sun_path.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "socket path too long",
        ));
    }
    for (d, s) in a.sun_path.iter_mut().zip(bytes) {
        *d = *s as i8;
    }
    Ok(a)
}

/// A fresh socket path in the temp folder (nothing there yet).
pub fn temp_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "ssb-{}-{:x}.sock",
        std::process::id(),
        crate::sys::now_ns()
    ))
}

impl UnixSock {
    #[allow(unsafe_code)]
    fn new() -> io::Result<Self> {
        startup();
        // SAFETY: FFI boundary; plain socket creation.
        let s = unsafe { socket(AF_UNIX as i32, SOCK_STREAM, 0) };
        if s == INVALID_SOCKET {
            return Err(io::Error::last_os_error());
        }
        let s = UnixSock(s);
        crate::sys::set_socket_buffers(s.0)?;
        Ok(s)
    }

    /// Listens on `path` (one pending connection).
    #[allow(unsafe_code)]
    pub fn listen(path: &Path) -> io::Result<Self> {
        let s = Self::new()?;
        let a = addr(path)?;
        // SAFETY: FFI boundary; a valid socket and address of the stated size.
        check(unsafe {
            bind(
                s.0,
                &a as *const SOCKADDR_UN as *const SOCKADDR,
                std::mem::size_of::<SOCKADDR_UN>() as i32,
            )
        })?;
        // SAFETY: as above.
        check(unsafe { listen(s.0, 1) })?;
        Ok(s)
    }

    #[allow(unsafe_code)]
    pub fn accept(&self) -> io::Result<Self> {
        // SAFETY: FFI boundary; the peer address is not wanted.
        let c = unsafe { accept(self.0, std::ptr::null_mut(), std::ptr::null_mut()) };
        if c == INVALID_SOCKET {
            return Err(io::Error::last_os_error());
        }
        let c = UnixSock(c);
        crate::sys::set_socket_buffers(c.0)?;
        Ok(c)
    }

    #[allow(unsafe_code)]
    pub fn connect(path: &Path) -> io::Result<Self> {
        let s = Self::new()?;
        let a = addr(path)?;
        // SAFETY: FFI boundary; a valid socket and address of the stated size.
        check(unsafe {
            connect(
                s.0,
                &a as *const SOCKADDR_UN as *const SOCKADDR,
                std::mem::size_of::<SOCKADDR_UN>() as i32,
            )
        })?;
        Ok(s)
    }
}

impl Read for UnixSock {
    #[allow(unsafe_code)]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(i32::MAX as usize) as i32;
        // SAFETY: FFI boundary; writes at most `len` bytes into `buf`.
        let n = check(unsafe { recv(self.0, buf.as_mut_ptr(), len, 0) })?;
        Ok(n as usize)
    }
}

impl Write for UnixSock {
    #[allow(unsafe_code)]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let len = buf.len().min(i32::MAX as usize) as i32;
        // SAFETY: FFI boundary; reads at most `len` bytes from `buf`.
        let n = check(unsafe { send(self.0, buf.as_ptr(), len, 0) })?;
        Ok(n as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for UnixSock {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: FFI boundary; our own socket, closed once.
        unsafe { closesocket(self.0) };
    }
}
