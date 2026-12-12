//! The seal: a macOS sandbox padkit puts on itself before it reads the
//! controller. The kernel then refuses it the network, starting programs and
//! reading the home folder. A process cannot take its sandbox off, and anyone
//! can ask the kernel about it from outside (`padkit verify`,
//! scripts/prove-offline.sh). PRIVACY.md says what this does not cover.

use std::ffi::{c_char, c_int, CStr, CString};
use std::path::{Path, PathBuf};

extern "C" {
    // Deprecated in the headers, with no replacement for a process that is
    // not from the App Store. Browsers seal their own processes with it.
    fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
    fn sandbox_free_error(error: *mut c_char);
    fn sandbox_check(pid: libc::pid_t, operation: *const c_char, filter: c_int, ...) -> c_int;
}

const FILTER_NONE: c_int = 0;
const FILTER_PATH: c_int = 1;
const FILTER_GLOBAL_NAME: c_int = 2;

/// System services that would use the network, or hand over the clipboard,
/// on padkit's behalf.
const DENIED_SERVICES: [&str; 5] = [
    "com.apple.nsurlsessiond",
    "com.apple.nsurlstorage-cache",
    "com.apple.dnssd.service",
    "com.apple.cloudd",
    "com.apple.pasteboard.1",
];

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or("/var/empty".into())
}

/// A path as a sandbox string. The kernel compares real paths, so links are
/// resolved: the whole path if it exists, else its folder.
fn quoted(p: &Path) -> String {
    let real = p.canonicalize().ok().or_else(|| Some(p.parent()?.canonicalize().ok()?.join(p.file_name()?)));
    let s = real.unwrap_or_else(|| p.into()).to_string_lossy().into_owned();
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The rules. `read` and `write` are the files this run was pointed at (the
/// layout, the log).
fn rules(read: &[&Path], write: &[&Path]) -> String {
    let support = home().join("Library/Application Support/padkit");
    let sockets: String =
        ["padkit.sock", "wine-pad.sock"].iter().map(|s| format!(" (literal {})", quoted(&support.join(s)))).collect();
    let services: String = DENIED_SERVICES.iter().map(|s| format!(" (global-name \"{s}\")")).collect();
    let literals = |v: &[&Path]| v.iter().map(|p| format!(" (literal {})", quoted(p))).collect::<String>();
    // The program's own folder: padkit.app, or target/ in development.
    let exe = std::env::current_exe().unwrap_or_default();
    let bundle = exe.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).or(exe.parent()).unwrap_or(&exe);
    let steam = home().join("Library/Application Support/Steam/config/virtualgamepadinfo.txt");
    format!(
        "(version 1)
(allow default)
(deny network*)
(allow network-bind network-inbound network-outbound{sockets})
(allow network-outbound (literal \"/private/var/run/syslog\"))
(deny process-exec* process-fork)
(deny lsopen appleevent-send)
(deny mach-lookup{services})
(deny file-write*)
(allow file-write* (subpath {support}){write} (literal \"/dev/null\"))
(deny file-read-data (subpath {home}))
(allow file-read-data (subpath {config}) (subpath {support}) (subpath {bundle}) (literal {steam}){read}{write})
",
        support = quoted(&support),
        home = quoted(&home()),
        config = quoted(&home().join(".config/padkit")),
        bundle = quoted(bundle),
        steam = quoted(&steam),
        read = literals(read),
        write = literals(write),
    )
}

/// Seals this process for the rest of its life.
pub fn seal(read: &[&Path], write: &[&Path]) -> Result<(), String> {
    // The rules name this folder's real path, so it has to exist.
    let _ = std::fs::create_dir_all(home().join("Library/Application Support/padkit"));
    let profile = CString::new(rules(read, write)).map_err(|e| e.to_string())?;
    let mut err: *mut c_char = std::ptr::null_mut();
    unsafe {
        if sandbox_init(profile.as_ptr(), 0, &mut err) == 0 {
            return Ok(());
        }
        let why = if err.is_null() { "unknown error".into() } else { CStr::from_ptr(err).to_string_lossy().into_owned() };
        if !err.is_null() {
            sandbox_free_error(err);
        }
        Err(why)
    }
}

/// Asks the kernel whether it refuses `pid` an operation.
fn denied(pid: i32, operation: &CStr, filter: Option<(c_int, &str)>) -> bool {
    unsafe {
        match filter {
            None => sandbox_check(pid, operation.as_ptr(), FILTER_NONE) == 1,
            Some((kind, value)) => {
                let Ok(v) = CString::new(value) else { return false };
                sandbox_check(pid, operation.as_ptr(), kind, v.as_ptr()) == 1
            }
        }
    }
}

/// What the kernel refuses `pid`: (what, refused).
pub fn facts(pid: i32) -> Vec<(&'static str, bool)> {
    let documents = home().join("Documents").to_string_lossy().into_owned();
    vec![
        ("connect to the network", denied(pid, c"network-outbound", None)),
        ("accept network connections", denied(pid, c"network-inbound", None)),
        ("use the system's download service", denied(pid, c"mach-lookup", Some((FILTER_GLOBAL_NAME, DENIED_SERVICES[0])))),
        ("look up internet names", denied(pid, c"mach-lookup", Some((FILTER_GLOBAL_NAME, DENIED_SERVICES[2])))),
        ("start another program", denied(pid, c"process-fork", None)),
        ("open links or apps", denied(pid, c"lsopen", None)),
        ("read your Documents", denied(pid, c"file-read-data", Some((FILTER_PATH, &documents)))),
        ("write to your Documents", denied(pid, c"file-write-create", Some((FILTER_PATH, &documents)))),
    ]
}

pub fn sealed(pid: i32) -> bool {
    facts(pid).iter().all(|(_, refused)| *refused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::net::{TcpListener, TcpStream, UdpSocket};

    /// The seal can't come off, so the check runs in a child test process.
    #[test]
    fn the_kernel_refuses_everything_listed() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "platform::seal::tests::sealed_child", "--ignored", "--nocapture", "--test-threads=1"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }

    #[test]
    #[ignore = "seals its process; run by the_kernel_refuses_everything_listed"]
    fn sealed_child() {
        // Real listeners, reachable until the seal goes on.
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = tcp.local_addr().unwrap();
        TcpStream::connect(to).expect("the network works before the seal");
        let pid = std::process::id() as i32;
        assert!(!sealed(pid));

        seal(&[], &[]).unwrap();

        let refused = |e: std::io::Error| assert_eq!(e.kind(), ErrorKind::PermissionDenied, "{e}");
        refused(TcpStream::connect(to).unwrap_err());
        // macOS may refuse the bind or the send; either way nothing leaves.
        refused(UdpSocket::bind("127.0.0.1:0").and_then(|u| u.send_to(b"x", to)).unwrap_err());
        refused(TcpListener::bind("127.0.0.1:0").map(|_| ()).unwrap_err());
        refused(std::process::Command::new("/usr/bin/true").spawn().map(|_| ()).unwrap_err());
        refused(std::fs::read_dir(home()).map(|_| ()).unwrap_err());
        refused(std::fs::write(std::env::temp_dir().join("padkit-seal"), "x").unwrap_err());
        for (what, refused) in facts(pid) {
            assert!(refused, "the kernel would let padkit {what}");
        }
    }

    #[test]
    fn paths_are_escaped() {
        assert_eq!(quoted(Path::new("/nope/a\"b\\c")), r#""/nope/a\"b\\c""#);
    }
}
