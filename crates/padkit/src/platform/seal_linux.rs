//! The seal on Linux. A seccomp filter refuses every network socket, every
//! new connection of any kind, and starting programs; Landlock refuses the
//! user's files. A process can't take either off. SDL needs netlink to hear
//! about controllers being plugged in, and the display connection is made
//! before the seal.

use std::path::Path;

/// The agent reads the controller; the app edits the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Agent,
    App,
}

pub const SEALED: &str = "sealed: the kernel now refuses padkit the network, other programs and your files";

pub fn status(_expected: bool) -> String {
    if sealed(std::process::id() as i32) {
        "network: blocked by the kernel (padkit verify)".into()
    } else {
        "network: NOT BLOCKED (see the log)".into()
    }
}

#[cfg(target_arch = "x86_64")]
const ARCH: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
const ARCH: u32 = 0xC000_00B7;

const IO_URING_SETUP: i64 = 425;
const PIDFD_GETFD: i64 = 438;

/// The seccomp filter: a list of syscalls to refuse, the rest allowed.
fn filter(role: Role) -> Vec<libc::sock_filter> {
    use libc::*;
    let ins = |code: u32, jt: u8, jf: u8, k: u32| sock_filter { code: code as u16, jt, jf, k };
    let load = |offset: u32| ins(BPF_LD | BPF_W | BPF_ABS, 0, 0, offset);
    let refuse = |errno: i32| ins(BPF_RET | BPF_K, 0, 0, SECCOMP_RET_ERRNO | errno as u32);
    let allow = ins(BPF_RET | BPF_K, 0, 0, SECCOMP_RET_ALLOW);
    let eq = |k: u32, jt: u8, jf: u8| ins(BPF_JMP | BPF_JEQ | BPF_K, jt, jf, k);
    const NR: u32 = 0;
    const ARG0: u32 = 16; // its low half, on a little-endian machine

    let mut f = vec![load(4), eq(ARCH, 1, 0), ins(BPF_RET | BPF_K, 0, 0, SECCOMP_RET_KILL_PROCESS), load(NR)];
    // The x32 twins of every syscall.
    f.extend([ins(BPF_JMP | BPF_JGE | BPF_K, 0, 1, 0x4000_0000), refuse(EPERM)]);
    // Sockets: only local ones and netlink.
    f.extend([
        eq(SYS_socket as u32, 0, 5),
        load(ARG0),
        eq(AF_UNIX as u32, 1, 0),
        eq(AF_NETLINK as u32, 0, 1),
        allow,
        refuse(EACCES),
    ]);
    // Threads yes, processes no. clone3 hides its flags behind a pointer, so
    // libc is told it doesn't exist and uses clone.
    f.extend([
        eq(SYS_clone as u32, 0, 4),
        load(ARG0),
        ins(BPF_JMP | BPF_JSET | BPF_K, 0, 1, CLONE_THREAD as u32),
        allow,
        refuse(EPERM),
        eq(SYS_clone3 as u32, 0, 1),
        refuse(ENOSYS),
    ]);
    let mut never = vec![
        SYS_execve,
        SYS_execveat,
        SYS_ptrace,
        SYS_process_vm_readv,
        SYS_process_vm_writev,
        PIDFD_GETFD,
        SYS_bpf,
    ];
    // io_uring can open sockets without asking for a socket.
    never.extend([IO_URING_SETUP, IO_URING_SETUP + 1, IO_URING_SETUP + 2]);
    #[cfg(target_arch = "x86_64")]
    never.extend([SYS_fork, SYS_vfork]);
    for nr in never {
        f.extend([eq(nr as u32, 0, 1), refuse(EPERM)]);
    }
    if role == Role::Agent {
        // Every connection it needs was made before the seal, so not even the
        // message bus can be asked for anything.
        f.extend([eq(SYS_connect as u32, 0, 1), refuse(EACCES)]);
    }
    f.push(allow);
    f
}

// ── Landlock ────────────────────────────────────────────────────────────

const READ: u64 = 1 << 2 | 1 << 3; // READ_FILE, READ_DIR
const WRITE_FILE: u64 = 1 << 1;
/// EXECUTE, WRITE_FILE, and making, removing and renaming anything.
const CHANGE: u64 = 1 | WRITE_FILE | 0b1_1111_1111 << 4;

/// Allows reading the system and padkit's own files, and writing only the
/// latter. Returns whether the kernel has Landlock.
fn landlock(role: Role, read: &[&Path], write: &[&Path]) -> Result<bool, String> {
    let sys = |r: i64| {
        if r < 0 {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(r)
        }
    };
    unsafe {
        let version = libc::syscall(libc::SYS_landlock_create_ruleset, std::ptr::null::<u8>(), 0usize, 1u32);
        if version < 1 {
            return Ok(false);
        }
        let handled: u64 = READ | CHANGE;
        let fd = sys(libc::syscall(libc::SYS_landlock_create_ruleset, &handled, 8usize, 0u32))? as i32;
        let allow = |p: &Path, access: u64| {
            use std::os::unix::ffi::OsStrExt;
            let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else {
                return;
            };
            let at = libc::open(c.as_ptr(), libc::O_PATH | libc::O_CLOEXEC);
            if at < 0 {
                return;
            }
            // A file takes only the rights files have.
            let access = if p.is_dir() { access } else { access & (1 << 2 | WRITE_FILE) };
            #[repr(C, packed)]
            struct PathBeneath {
                access: u64,
                fd: i32,
            }
            let rule = PathBeneath { access, fd: at };
            libc::syscall(libc::SYS_landlock_add_rule, fd, 1u32, &rule, 0u32);
            libc::close(at);
        };
        // Devices are files: the controller, uinput.
        allow(Path::new("/dev"), READ | WRITE_FILE);
        for p in ["/sys", "/proc", "/usr", "/lib", "/lib64", "/etc", "/run/udev", "/nix/store", "/opt"] {
            allow(Path::new(p), READ);
        }
        allow(&crate::paths::support(), READ | CHANGE & !1);
        write.iter().for_each(|p| allow(p, READ | WRITE_FILE));
        // An editor that saves by renaming makes a new file, so it is the
        // layout's folder that counts, and the one a link to it leads to.
        let layouts = if role == Role::App { READ | CHANGE & !1 } else { READ };
        for p in read {
            let real = p.canonicalize().ok();
            for dir in [Some(*p), real.as_deref()].into_iter().flatten().filter_map(Path::parent) {
                allow(dir, layouts);
            }
        }
        if role == Role::App {
            crate::games::folders().iter().for_each(|p| allow(p, READ));
        }
        sys(libc::syscall(libc::SYS_landlock_restrict_self, fd, 0u32))?;
        libc::close(fd);
    }
    Ok(true)
}

/// Seals every thread of this process for the rest of its life.
pub fn seal(role: Role, read: &[&Path], write: &[&Path]) -> Result<(), String> {
    let _ = std::fs::create_dir_all(crate::paths::support());
    unsafe {
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // Landlock covers this thread and the ones it starts; the agent's
        // other threads only pass text between a socket and this one.
        if !landlock(role, read, write)? {
            crate::log("this kernel has no Landlock, so it won't refuse padkit your files; the network is still refused");
        }
        let mut f = filter(role);
        let prog = libc::sock_fprog { len: f.len() as u16, filter: f.as_mut_ptr() };
        if libc::syscall(
            libc::SYS_seccomp,
            libc::SECCOMP_SET_MODE_FILTER,
            libc::SECCOMP_FILTER_FLAG_TSYNC,
            &prog,
        ) != 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}

/// Whether a process runs under a filter it can't leave, from its /proc entry.
pub fn sealed(pid: i32) -> bool {
    let s = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let has =
        |k: &str, v: &str| s.lines().any(|l| l.split_once(':').is_some_and(|(a, b)| a == k && b.trim() == v));
    has("Seccomp", "2") && has("NoNewPrivs", "1")
}

pub fn facts(pid: i32) -> Vec<(&'static str, bool)> {
    vec![("leave the filter that blocks the network and other programs", sealed(pid))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::home;
    use std::net::{TcpListener, TcpStream, UdpSocket};
    use std::os::unix::net::{UnixListener, UnixStream};

    /// The seal can't come off, so the check runs in a child test process.
    #[test]
    fn the_kernel_refuses_everything_listed() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "platform::seal::tests::sealed_child",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }

    #[test]
    #[ignore = "seals its process; run by the_kernel_refuses_everything_listed"]
    fn sealed_child() {
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = tcp.local_addr().unwrap();
        TcpStream::connect(to).expect("the network works before the seal");
        let bus = std::env::temp_dir().join(format!("padkit-bus-{}", std::process::id()));
        let _listener = UnixListener::bind(&bus).unwrap();
        UnixStream::connect(&bus).unwrap();
        let secret = home().join(format!(".padkit-secret-{}", std::process::id()));
        std::fs::write(&secret, "x").unwrap();
        let locked =
            unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, std::ptr::null::<u8>(), 0usize, 1u32) }
                > 0;
        let pid = std::process::id() as i32;
        assert!(!sealed(pid));
        // A thread from before the seal is under it too.
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let early = std::thread::spawn(move || {
            wait.recv().unwrap();
            TcpStream::connect(to).is_err()
        });

        seal(Role::Agent, &[], &[]).unwrap();

        assert!(sealed(pid));
        assert!(TcpStream::connect(to).is_err(), "TCP");
        assert!(
            TcpStream::connect("[::1]:9").is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied),
            "IPv6"
        );
        assert!(UdpSocket::bind("127.0.0.1:0").is_err(), "UDP");
        assert!(TcpListener::bind("127.0.0.1:0").is_err(), "listening");
        assert!(UnixStream::connect(&bus).is_err(), "the message bus");
        assert!(std::process::Command::new("/bin/true").spawn().is_err(), "programs");
        go.send(()).unwrap();
        assert!(early.join().unwrap(), "a thread from before the seal");
        assert_eq!(unsafe { libc::syscall(IO_URING_SETUP, 1, std::ptr::null::<u8>()) }, -1);
        std::thread::spawn(|| ()).join().expect("threads still start");
        if locked {
            assert!(std::fs::read(&secret).is_err(), "home files");
            assert!(std::fs::write(std::env::temp_dir().join("padkit-seal"), "x").is_err(), "writing");
            assert!(std::fs::read_dir("/dev/input").is_ok() || !Path::new("/dev/input").exists());
        } else {
            println!("no Landlock on this kernel");
        }
        let _ = std::fs::remove_file(&secret);
    }
}
