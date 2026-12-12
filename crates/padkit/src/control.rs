//! The agent's control channel: a Unix socket on the Mac and Linux, a named
//! pipe on Windows. Neither is a network socket. One line in, a reply out;
//! `monitor` and `watch` stream.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc;

pub enum Reply {
    Text(String),
    /// Lines until the agent drops the sender or the client goes away.
    Stream(String, mpsc::Receiver<String>),
}

pub struct Request {
    pub line: String,
    pub reply: mpsc::Sender<Reply>,
}

pub const NOT_RUNNING: &str = "padkit is not running (start it with 'padkit start')";

#[cfg(unix)]
mod channel {
    use std::os::fd::AsRawFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    pub type Conn = UnixStream;

    pub fn path() -> PathBuf {
        crate::paths::support().join("padkit.sock")
    }

    pub fn listen() -> std::io::Result<impl Iterator<Item = Conn> + Send> {
        let p = path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        // A stale socket from a crash; a live agent answers, and then we stop.
        if UnixStream::connect(&p).is_ok() {
            return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, "another agent is running"));
        }
        let _ = std::fs::remove_file(&p);
        let l = UnixListener::bind(&p)?;
        Ok(std::iter::from_fn(move || loop {
            if let Ok((c, _)) = l.accept() {
                return Some(c);
            }
        }))
    }

    pub fn connect() -> std::io::Result<Conn> {
        UnixStream::connect(path())
    }

    /// The agent's pid, as the kernel gives it for the socket's other end.
    pub fn peer(c: &Conn) -> Option<i32> {
        unsafe {
            #[cfg(target_os = "macos")]
            let (level, name, mut v) = (libc::SOL_LOCAL, libc::LOCAL_PEERPID, 0 as libc::pid_t);
            #[cfg(not(target_os = "macos"))]
            let (level, name, mut v) =
                (libc::SOL_SOCKET, libc::SO_PEERCRED, std::mem::zeroed::<libc::ucred>());
            let mut len = std::mem::size_of_val(&v) as libc::socklen_t;
            if libc::getsockopt(c.as_raw_fd(), level, name, (&raw mut v).cast(), &mut len) != 0 {
                return None;
            }
            #[cfg(target_os = "macos")]
            return Some(v);
            #[cfg(not(target_os = "macos"))]
            return Some(v.pid);
        }
    }
}

#[cfg(windows)]
mod channel {
    use std::fs::File;
    use std::io::Error;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows_sys::Win32::Foundation::{
        GetLastError, LocalFree, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };

    pub type Conn = File;

    /// One per user, so two people signed in to one PC don't meet.
    fn name() -> String {
        format!(r"\\.\pipe\padkit-{}", std::env::var("USERNAME").unwrap_or_default())
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// One end waiting for a client. Only its owner and the system may open
    /// it, and no other machine can.
    fn instance(first: bool) -> std::io::Result<File> {
        unsafe {
            let mut sd = std::ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide("D:P(A;;GA;;;OW)(A;;GA;;;SY)").as_ptr(),
                1,
                &mut sd,
                std::ptr::null_mut(),
            ) == 0
            {
                return Err(Error::last_os_error());
            }
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let open = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
            let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
            let h = CreateNamedPipeW(
                wide(&name()).as_ptr(),
                open,
                mode,
                PIPE_UNLIMITED_INSTANCES,
                1 << 16,
                1 << 16,
                0,
                &sa,
            );
            let err = Error::last_os_error();
            LocalFree(sd as _);
            if h == INVALID_HANDLE_VALUE {
                Err(err)
            } else {
                Ok(File::from_raw_handle(h as _))
            }
        }
    }

    pub fn listen() -> std::io::Result<impl Iterator<Item = Conn> + Send> {
        // Fails if any other program already has a pipe by this name.
        let mut next = Some(instance(true)?);
        Ok(std::iter::from_fn(move || loop {
            let Some(pipe) = next.take().or_else(|| instance(false).ok()) else {
                std::thread::sleep(std::time::Duration::from_millis(200));
                continue;
            };
            let ok = unsafe {
                ConnectNamedPipe(pipe.as_raw_handle() as _, std::ptr::null_mut()) != 0
                    || GetLastError() == ERROR_PIPE_CONNECTED
            };
            // The next one exists before this one is handed out, so a client never finds none.
            next = instance(false).ok();
            if ok {
                return Some(pipe);
            }
        }))
    }

    pub fn connect() -> std::io::Result<Conn> {
        for _ in 0..50 {
            match std::fs::OpenOptions::new().read(true).write(true).open(name()) {
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                r => return r,
            }
        }
        Err(Error::from_raw_os_error(ERROR_PIPE_BUSY as i32))
    }

    pub fn peer(c: &Conn) -> Option<i32> {
        let mut pid = 0;
        (unsafe { GetNamedPipeServerProcessId(c.as_raw_handle() as _, &mut pid) } != 0).then_some(pid as i32)
    }
}

/// Accepts connections on a thread; requests arrive on the returned receiver.
pub fn serve() -> std::io::Result<mpsc::Receiver<Request>> {
    let incoming = channel::listen()?;
    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::spawn(move || {
        for conn in incoming {
            let tx = tx.clone();
            std::thread::spawn(move || answer(conn, tx));
        }
    });
    Ok(rx)
}

/// One request per connection.
fn answer(conn: channel::Conn, tx: mpsc::Sender<Request>) {
    let mut r = BufReader::new(conn);
    let mut line = String::new();
    // Nobody needs a longer command, and nobody gets to fill memory with one.
    if r.by_ref().take(4096).read_line(&mut line).is_err() {
        return;
    }
    let (rtx, rrx) = mpsc::channel();
    if tx.send(Request { line: line.trim().to_string(), reply: rtx }).is_err() {
        return;
    }
    let w = r.get_mut();
    let mut say = |s: &str| w.write_all(format!("{s}\n").as_bytes()).and_then(|_| w.flush());
    match rrx.recv() {
        Ok(Reply::Text(t)) => {
            let _ = say(&t);
        }
        Ok(Reply::Stream(head, lines)) => {
            if !head.is_empty() && say(&head).is_err() {
                return;
            }
            for l in lines {
                if say(&l).is_err() {
                    return;
                }
            }
        }
        Err(_) => {}
    }
}

pub fn agent_pid() -> Result<i32, String> {
    let c = channel::connect().map_err(|_| NOT_RUNNING.to_string())?;
    channel::peer(&c).ok_or_else(|| std::io::Error::last_os_error().to_string())
}

/// Sends one command and hands back the reply, to be read line by line.
pub fn open(line: &str) -> Result<impl BufRead + Send, String> {
    let conn = channel::connect().map_err(|_| NOT_RUNNING.to_string())?;
    let mut r = BufReader::new(conn);
    r.get_mut().write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
    Ok(r)
}

/// Sends one command and returns the whole reply.
pub fn ask(line: &str) -> Result<String, String> {
    let mut s = String::new();
    open(line)?.read_to_string(&mut s).or_else(ended).map_err(|e| e.to_string())?;
    Ok(s.trim_end().into())
}

/// Sends one command to the running agent and prints what comes back.
pub fn send(line: &str) -> Result<(), String> {
    let mut r = open(line)?;
    let mut out = std::io::stdout();
    let mut buf = String::new();
    while r.read_line(&mut buf).or_else(ended).map_err(|e| e.to_string())? > 0 {
        let _ = out.write_all(buf.as_bytes());
        let _ = out.flush();
        buf.clear();
    }
    Ok(())
}

/// A pipe whose other end closed is an error on Windows; it is just the end.
fn ended(e: std::io::Error) -> std::io::Result<usize> {
    if e.kind() == std::io::ErrorKind::BrokenPipe {
        Ok(0)
    } else {
        Err(e)
    }
}
