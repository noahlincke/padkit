//! The seal on Windows, in two halves. padkit gives up starting programs by
//! itself, for good. Blocking the network takes an administrator, so the
//! installer adds a Windows Firewall rule for padkit.exe, and this checks it
//! is there. Neither can be lifted from inside padkit.

use std::path::Path;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
};
use windows_sys::Win32::System::SystemServices::PROCESS_MITIGATION_CHILD_PROCESS_POLICY;
use windows_sys::Win32::System::Threading::{
    GetProcessMitigationPolicy, OpenProcess, ProcessChildProcessPolicy, QueryFullProcessImageNameW,
    SetProcessMitigationPolicy, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// The agent reads the controller; the app edits the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Agent,
    App,
}

pub const SEALED: &str = "sealed: Windows now refuses padkit starting other programs";

pub fn seal(_role: Role, _read: &[&Path], _write: &[&Path]) -> Result<(), String> {
    unsafe {
        let mut p: PROCESS_MITIGATION_CHILD_PROCESS_POLICY = std::mem::zeroed();
        p.Anonymous.Flags = 1; // NoChildProcessCreation
        if SetProcessMitigationPolicy(
            ProcessChildProcessPolicy,
            (&raw const p).cast(),
            std::mem::size_of_val(&p),
        ) == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}

pub fn status(_expected: bool) -> String {
    if firewall_blocks_this() {
        "network: blocked by Windows Firewall (padkit verify)".into()
    } else {
        "network: not blocked; padkit has no network code, but no firewall rule enforces it".into()
    }
}

pub fn firewall_blocks_this() -> bool {
    std::env::current_exe().is_ok_and(|e| firewall_blocks(&e.to_string_lossy()))
}

/// What Windows refuses `pid`: (what, refused).
pub fn facts(pid: i32) -> Vec<(&'static str, bool)> {
    let exe = exe_of(pid).unwrap_or_default();
    vec![
        ("connect to the network, or accept connections", firewall_blocks(&exe)),
        ("start another program", no_children(pid)),
    ]
}

fn no_children(pid: i32) -> bool {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION, 0, pid as u32);
        let mut p: PROCESS_MITIGATION_CHILD_PROCESS_POLICY = std::mem::zeroed();
        let ok = h != 0
            && GetProcessMitigationPolicy(
                h,
                ProcessChildProcessPolicy,
                (&raw mut p).cast(),
                std::mem::size_of_val(&p),
            ) != 0;
        CloseHandle(h);
        ok && p.Anonymous.Flags & 1 == 1
    }
}

fn exe_of(pid: i32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = h != 0 && QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

const POLICY: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy";

fn profiles_enabled(read: impl Fn(&str) -> Option<u32>) -> bool {
    ["DomainProfile", "StandardProfile", "PublicProfile"].into_iter().all(|p| read(p) == Some(1))
}

/// Whether the firewall is on and blocks this program both ways.
fn firewall_blocks(exe: &str) -> bool {
    let on = profiles_enabled(|p| Reg::open(&format!(r"{POLICY}\{p}"))?.number("EnableFirewall"));
    let rules = Reg::open(&format!(r"{POLICY}\FirewallRules")).map(|k| k.texts()).unwrap_or_default();
    on && ["Out", "In"].iter().all(|dir| rules.iter().any(|r| blocks(r, exe, dir)))
}

/// Reads one rule as the registry keeps it:
/// `v2.31|Action=Block|Active=TRUE|Dir=Out|App=C:\...\padkit.exe|Name=...|`.
fn blocks(rule: &str, exe: &str, dir: &str) -> bool {
    let fields: Vec<(&str, &str)> = rule.split('|').filter_map(|f| f.split_once('=')).collect();
    let is = |k: &str, v: &str| fields.iter().any(|(a, b)| *a == k && b.eq_ignore_ascii_case(v));
    // A rule narrowed to some ports, addresses or networks isn't this one.
    let plain = fields
        .iter()
        .all(|(k, _)| matches!(*k, "Action" | "Active" | "Dir" | "App" | "Name" | "Desc" | "EmbedCtxt"));
    plain && is("Action", "Block") && is("Active", "TRUE") && is("Dir", dir) && is("App", exe)
}

struct Reg(HKEY);

impl Drop for Reg {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

impl Reg {
    fn open(path: &str) -> Option<Reg> {
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut k: HKEY = 0;
        (unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide.as_ptr(), 0, KEY_READ, &mut k) } == 0)
            .then_some(Reg(k))
    }

    fn number(&self, name: &str) -> Option<u32> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let (mut v, mut n) = (0u32, 4u32);
        let r = unsafe {
            RegQueryValueExW(
                self.0,
                wide.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                (&raw mut v).cast(),
                &mut n,
            )
        };
        (r == 0 && n == 4).then_some(v)
    }

    /// Every text value.
    fn texts(&self) -> Vec<String> {
        let mut out = vec![];
        let (mut name, mut data) = ([0u16; 512], vec![0u16; 16384]);
        for i in 0.. {
            let (mut n, mut bytes, mut ty) = (name.len() as u32, (data.len() * 2) as u32, 0u32);
            let r = unsafe {
                RegEnumValueW(
                    self.0,
                    i,
                    name.as_mut_ptr(),
                    &mut n,
                    std::ptr::null(),
                    &mut ty,
                    data.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            match r {
                0 if ty == 1 => out.push(
                    String::from_utf16_lossy(&data[..bytes as usize / 2]).trim_end_matches('\0').to_string(),
                ),
                // Not text, or too long to be ours.
                0 | 234 => {}
                _ => break,
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_every_firewall_profile() {
        assert!(profiles_enabled(|_| Some(1)));
        for profile in ["DomainProfile", "StandardProfile", "PublicProfile"] {
            for bad in [None, Some(0)] {
                assert!(!profiles_enabled(|p| if p == profile { bad } else { Some(1) }));
            }
        }
    }

    #[test]
    fn only_a_rule_for_everything_counts() {
        let exe = r"C:\Users\me\AppData\Local\padkit\bin\padkit.exe";
        let rule = |extra: &str| {
            format!(r"v2.31|Action=Block|Active=TRUE|Dir=Out|{extra}App={exe}|Name=padkit: no network|")
        };
        assert!(blocks(&rule(""), &exe.to_uppercase(), "Out"));
        assert!(!blocks(&rule(""), exe, "In"));
        assert!(!blocks(&rule(""), r"C:\other.exe", "Out"));
        assert!(!blocks(&rule("Protocol=6|RPort=80|"), exe, "Out"));
        assert!(!blocks(&rule("Profile=Private|"), exe, "Out"));
        assert!(!blocks(&rule("").replace("Block", "Allow"), exe, "Out"));
        assert!(!blocks(&rule("").replace("TRUE", "FALSE"), exe, "Out"));
    }

    /// The policy can't come off, so the check runs in a child test process.
    #[test]
    fn windows_refuses_to_start_programs() {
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
    #[ignore = "seals its process; run by windows_refuses_to_start_programs"]
    fn sealed_child() {
        let run = || std::process::Command::new("cmd.exe").args(["/c", "exit"]).status();
        let pid = std::process::id() as i32;
        assert!(run().is_ok() && !no_children(pid));
        seal(Role::Agent, &[], &[]).unwrap();
        assert!(run().is_err() && no_children(pid));
    }
}
