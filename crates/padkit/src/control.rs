//! The agent's control channel, standard library only: a Unix socket on the
//! Mac, loopback TCP on Windows. One line in, a reply out; `monitor` streams.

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

trait Conn: Read + Write + Send {}
impl<T: Read + Write + Send> Conn for T {}

const NOT_RUNNING: &str = "padkit is not running (start it with 'padkit agent')";

#[cfg(windows)]
const ADDR: &str = "127.0.0.1:47231";

#[cfg(unix)]
fn socket_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or("/tmp".into());
    std::path::PathBuf::from(home).join("Library/Application Support/padkit/padkit.sock")
}

#[cfg(windows)]
fn listen() -> std::io::Result<Box<dyn Iterator<Item = Box<dyn Conn>> + Send>> {
    let l = std::net::TcpListener::bind(ADDR)?;
    Ok(Box::new(std::iter::from_fn(move || loop {
        if let Ok((c, _)) = l.accept() {
            return Some(Box::new(c) as Box<dyn Conn>);
        }
    })))
}

#[cfg(unix)]
fn listen() -> std::io::Result<Box<dyn Iterator<Item = Box<dyn Conn>> + Send>> {
    let p = socket_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    // A stale socket from a crash; a live agent answers, and then we stop.
    if std::os::unix::net::UnixStream::connect(&p).is_ok() {
        return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, "another agent is running"));
    }
    let _ = std::fs::remove_file(&p);
    let l = std::os::unix::net::UnixListener::bind(&p)?;
    Ok(Box::new(std::iter::from_fn(move || loop {
        if let Ok((c, _)) = l.accept() {
            return Some(Box::new(c) as Box<dyn Conn>);
        }
    })))
}

#[cfg(windows)]
fn connect() -> std::io::Result<Box<dyn Conn>> {
    Ok(Box::new(std::net::TcpStream::connect(ADDR)?))
}

#[cfg(unix)]
fn connect() -> std::io::Result<Box<dyn Conn>> {
    Ok(Box::new(std::os::unix::net::UnixStream::connect(socket_path())?))
}

/// Accepts connections on a thread; requests arrive on the returned receiver.
pub fn serve() -> std::io::Result<mpsc::Receiver<Request>> {
    let incoming = listen()?;
    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::spawn(move || {
        for conn in incoming {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(conn);
                let mut line = String::new();
                // Only the first line counts; an HTTP request line is never a command.
                if r.read_line(&mut line).is_err() {
                    return;
                }
                let (rtx, rrx) = mpsc::channel();
                if tx.send(Request { line: line.trim().to_string(), reply: rtx }).is_err() {
                    return;
                }
                let w = r.get_mut();
                match rrx.recv() {
                    Ok(Reply::Text(t)) => {
                        let _ = w.write_all(format!("{t}\n").as_bytes());
                    }
                    Ok(Reply::Stream(head, lines)) => {
                        if w.write_all(format!("{head}\n").as_bytes()).is_err() {
                            return;
                        }
                        for l in lines {
                            if w.write_all(format!("{l}\n").as_bytes()).is_err() {
                                return;
                            }
                        }
                    }
                    Err(_) => {}
                }
            });
        }
    });
    Ok(rx)
}

/// The running agent's pid, as the kernel gives it for the other end of the
/// control socket.
#[cfg(target_os = "macos")]
pub fn agent_pid() -> Result<i32, String> {
    use std::os::fd::AsRawFd;
    let s = std::os::unix::net::UnixStream::connect(socket_path()).map_err(|_| NOT_RUNNING.to_string())?;
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let r = unsafe {
        libc::getsockopt(s.as_raw_fd(), libc::SOL_LOCAL, libc::LOCAL_PEERPID, (&mut pid as *mut libc::pid_t).cast(), &mut len)
    };
    if r == 0 { Ok(pid) } else { Err(std::io::Error::last_os_error().to_string()) }
}

/// Sends one command to the running agent and prints what comes back.
pub fn send(line: &str) -> Result<(), String> {
    let conn = connect().map_err(|_| NOT_RUNNING.to_string())?;
    let mut r = BufReader::new(conn);
    r.get_mut().write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut out = std::io::stdout();
    let mut buf = String::new();
    while r.read_line(&mut buf).map_err(|e| e.to_string())? > 0 {
        let _ = out.write_all(buf.as_bytes());
        let _ = out.flush();
        buf.clear();
    }
    Ok(())
}
