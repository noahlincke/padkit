//! macOS: CGEvent keys, mouse and scroll (needs `control_pane`), the front
//! app from NSWorkspace with a Wine game's Windows argv[0], a virtual Xbox
//! Wireless Controller through IOHIDUserDevice, and the permission checks.

use super::wine_pad::{self, WinePad};
use super::Backend;
use block2::RcBlock;
use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::data::CFData;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, Encode, Encoding};
use padkit_core::action::{Act, Key, MacKey, System};
use padkit_core::{xbox, AppInfo, Output, PadState, Platform};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_char, c_void, CStr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const LABEL: &str = "org.lincke.padkit";

// MARK: FFI

type Ref = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct CGPoint {
    x: f64,
    y: f64,
}

unsafe impl Encode for CGPoint {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}

/// A CGEventRef, as Objective-C describes one.
#[repr(transparent)]
struct EventRef(Ref);

unsafe impl Encode for EventRef {
    const ENCODING: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl CGRect {
    fn contains(&self, p: CGPoint) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceCreate(state: i32) -> Ref;
    fn CGEventSourceSetLocalEventsSuppressionInterval(src: Ref, secs: f64);
    fn CGEventCreate(src: Ref) -> Ref;
    fn CGEventGetLocation(e: Ref) -> CGPoint;
    fn CGEventCreateKeyboardEvent(src: Ref, key: u16, down: bool) -> Ref;
    fn CGEventCreateMouseEvent(src: Ref, ty: u32, at: CGPoint, button: u32) -> Ref;
    fn CGEventCreateScrollWheelEvent2(src: Ref, units: u32, count: u32, w1: i32, w2: i32, w3: i32) -> Ref;
    fn CGEventSetType(e: Ref, ty: u32);
    fn CGEventSetFlags(e: Ref, flags: u64);
    fn CGEventSetIntegerValueField(e: Ref, field: u32, v: i64);
    fn CGEventPost(tap: u32, e: Ref);
    fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(id: u32) -> CGRect;
    fn CGMainDisplayID() -> u32;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Ref;
    fn CGRectMakeWithDictionaryRepresentation(dict: Ref, rect: *mut CGRect) -> bool;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGPreflightListenEventAccess() -> bool;
    static kCGWindowOwnerPID: CFStringRef;
    static kCGWindowLayer: CFStringRef;
    static kCGWindowBounds: CFStringRef;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    // Not in the headers. The alternative, running Mission Control.app, would
    // need the seal to let padkit start programs.
    fn CoreDockSendNotification(name: CFStringRef, unknown: i32) -> i32;
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(opts: Ref) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOHIDRequestAccess(ty: u32) -> bool;
    fn IOHIDManagerCreate(alloc: Ref, options: u32) -> Ref;
    fn IOHIDManagerSetDeviceMatching(m: Ref, dict: Ref);
    fn IOHIDManagerCopyDevices(m: Ref) -> Ref;
    #[cfg(test)]
    fn IOHIDDeviceOpen(d: Ref, options: u32) -> i32;
    #[cfg(test)]
    fn IOHIDDeviceClose(d: Ref, options: u32) -> i32;
    fn IOHIDDeviceGetProperty(d: Ref, key: CFStringRef) -> Ref;
    fn IOHIDUserDeviceCreateWithProperties(alloc: Ref, props: Ref, options: u32) -> Ref;
    fn IOHIDUserDeviceRegisterGetReportBlock(d: Ref, block: Ref);
    fn IOHIDUserDeviceRegisterSetReportBlock(d: Ref, block: Ref);
    fn IOHIDUserDeviceSetDispatchQueue(d: Ref, q: Ref);
    fn IOHIDUserDeviceActivate(d: Ref);
    fn IOHIDUserDeviceCancel(d: Ref);
    fn IOHIDUserDeviceHandleReportWithTimeStamp(d: Ref, ts: u64, report: *const u8, len: isize) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(r: Ref);
    fn CFSetGetCount(s: Ref) -> isize;
    fn CFSetGetValues(s: Ref, out: *mut Ref);
}

#[link(name = "Security", kind = "framework")]
extern "C" {
    fn SecTaskCreateFromSelf(alloc: Ref) -> Ref;
    fn SecTaskCopyValueForEntitlement(task: Ref, name: CFStringRef, err: *mut Ref) -> Ref;
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}

extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: Ref) -> Ref;
    fn mach_absolute_time() -> u64;
}

// CGEventType, CGEventField, CGEventFlags.
const LEFT_DOWN: u32 = 1;
const LEFT_UP: u32 = 2;
const RIGHT_DOWN: u32 = 3;
const RIGHT_UP: u32 = 4;
const MOVED: u32 = 5;
const LEFT_DRAGGED: u32 = 6;
const RIGHT_DRAGGED: u32 = 7;
const FLAGS_CHANGED: u32 = 12;
const OTHER_DOWN: u32 = 25;
const OTHER_UP: u32 = 26;
const OTHER_DRAGGED: u32 = 27;
const CLICK_STATE: u32 = 1;
const AUTOREPEAT: u32 = 8;
const BUTTON_NUMBER: u32 = 3;
const DELTA_X: u32 = 4;
const DELTA_Y: u32 = 5;
const SCROLL_CONTINUOUS: u32 = 88;
const HID_TAP: u32 = 0;

fn modifier_flag(code: u16) -> Option<u64> {
    Some(match code {
        0x37 => 0x100000,       // Command
        0x38 | 0x3C => 0x20000, // Shift
        0x3A | 0x3D => 0x80000, // Option
        0x3B | 0x3E => 0x40000, // Control
        0x3F => 0x800000,       // Fn
        0x39 => 0x10000,        // Caps Lock
        _ => return None,
    })
}

/// Releases a CF object we own when it goes out of scope.
struct Owned(Ref);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}

fn nsstring(o: Option<Retained<AnyObject>>) -> Option<String> {
    let o = o?;
    let p: *const c_char = unsafe { msg_send![&*o, UTF8String] };
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

fn url_path(o: Option<Retained<AnyObject>>) -> Option<String> {
    let o = o?;
    nsstring(unsafe { msg_send![&*o, path] })
}

// MARK: Permissions and checks

pub fn accessibility() -> bool {
    unsafe { AXIsProcessTrusted() }
}
pub fn post_events() -> bool {
    unsafe { CGPreflightPostEventAccess() }
}
pub fn input_monitoring() -> bool {
    unsafe { CGPreflightListenEventAccess() }
}

/// Where System Settings lists the apps that may press keys. Apple keeps the
/// permission (`AXIsProcessTrusted`) and renames its list.
fn control_pane(macos: (u32, u32)) -> &'static str {
    match macos {
        (..=26, _) => "Accessibility",
        (27, ..=2) => "Device Control and Data Access",
        // There is an Accessibility list again, but only for screen readers
        // and the like that Apple has approved.
        _ => "System & App Protection Override",
    }
}

/// This Mac's version: (27, 2).
fn macos_version() -> (u32, u32) {
    let mut buf = [0u8; 32];
    let mut len = buf.len();
    let name = c"kern.osproductversion".as_ptr();
    let ok =
        unsafe { libc::sysctlbyname(name, buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) } == 0;
    let text = if ok { String::from_utf8_lossy(&buf[..len]).into_owned() } else { String::new() };
    parse_version(&text)
}

/// One that can't be read counts as newer than any, so it gets the newest name.
fn parse_version(text: &str) -> (u32, u32) {
    let mut parts = text.trim_end_matches('\0').split('.').map(|n| n.parse().ok());
    let major = parts.next().flatten().unwrap_or(u32::MAX);
    (major, parts.next().flatten().unwrap_or(0))
}

/// What to do for the permission to press keys, on this macOS.
fn control_help() -> String {
    let version = macos_version();
    let mut s = format!(
        "turn padkit on under System Settings > Privacy & Security > {}, so it can press keys and move the pointer",
        control_pane(version)
    );
    if version >= (27, 3) {
        s += "; let it control your Mac rather than chosen apps, or it only works in those";
    }
    s
}

pub fn permission_summary() -> String {
    let g = |b: bool| if b { "granted" } else { "MISSING" };
    format!(
        "permissions: {} {}, post events {}, Input Monitoring {}",
        control_pane(macos_version()),
        g(accessibility()),
        g(post_events()),
        g(input_monitoring())
    )
}

/// What to click when a grant is missing.
fn permission_help() -> Vec<String> {
    let mut v = vec![];
    if !accessibility() || !post_events() {
        v.push(control_help());
    }
    if !input_monitoring() {
        v.push("turn padkit on under System Settings > Privacy & Security > Input Monitoring, so it can read the controller".into());
    }
    v
}

/// How many HID devices this process can open, for the seal's test.
#[cfg(test)]
fn openable_devices() -> usize {
    unsafe {
        let m = Owned(IOHIDManagerCreate(std::ptr::null_mut(), 0));
        IOHIDManagerSetDeviceMatching(m.0, std::ptr::null_mut());
        let set = Owned(IOHIDManagerCopyDevices(m.0));
        let mut devs = vec![std::ptr::null_mut(); CFSetGetCount(set.0) as usize];
        CFSetGetValues(set.0, devs.as_mut_ptr());
        devs.iter().filter(|d| IOHIDDeviceOpen(**d, 0) == 0 && IOHIDDeviceClose(**d, 0) == 0).count()
    }
}

/// Valve HID devices macOS lists, whether or not this process may open them.
fn valve_devices() -> Vec<String> {
    unsafe {
        let m = Owned(IOHIDManagerCreate(std::ptr::null_mut(), 0));
        let matching = CFDictionary::from_CFType_pairs(&[(
            CFString::from_static_string("VendorID").as_CFType(),
            CFNumber::from(0x28DEi32).as_CFType(),
        )]);
        IOHIDManagerSetDeviceMatching(m.0, matching.as_concrete_TypeRef() as Ref);
        let set = Owned(IOHIDManagerCopyDevices(m.0));
        if set.0.is_null() {
            return vec![];
        }
        let mut devs = vec![std::ptr::null_mut(); CFSetGetCount(set.0) as usize];
        CFSetGetValues(set.0, devs.as_mut_ptr());
        let key = CFString::from_static_string("Product");
        let mut names = BTreeSet::new();
        for d in devs {
            let p = IOHIDDeviceGetProperty(d, key.as_concrete_TypeRef());
            if !p.is_null() {
                if let Some(s) = CFType::wrap_under_get_rule(p as _).downcast::<CFString>() {
                    names.insert(s.to_string());
                }
            }
        }
        names.into_iter().collect()
    }
}

/// macOS Steam with Steam Input on the controller turns it into its own
/// mouse and keyboard too, so every input would happen twice.
fn steam_warning() -> Option<String> {
    let running = autoreleasepool(|_| unsafe {
        let id: Retained<AnyObject> =
            msg_send![class!(NSString), stringWithUTF8String: c"com.valvesoftware.steam".as_ptr()];
        let apps: Retained<AnyObject> =
            msg_send![class!(NSRunningApplication), runningApplicationsWithBundleIdentifier: &*id];
        let n: usize = msg_send![&*apps, count];
        n > 0
    });
    if !running {
        return None;
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let text = std::fs::read_to_string(format!(
        "{home}/Library/Application Support/Steam/config/virtualgamepadinfo.txt"
    ))
    .unwrap_or_default();
    Some(if text.contains("type=steam") || text.contains("Steam Controller") {
        "Steam is running with this controller under Steam Input; quit Steam or turn Steam Input off for it, or every input happens twice".into()
    } else {
        "Steam is running; if the pointer moves twice as fast or the Guide button opens Steam, turn Steam Input off for this controller".into()
    })
}

/// Lines for `padkit check` and an agent-less `padkit status`: this
/// process's grants (from a terminal, the terminal's), Steam, the controller.
fn launch_agent() -> std::path::PathBuf {
    crate::paths::home().join(format!("Library/LaunchAgents/{LABEL}.plist"))
}

fn launchctl(args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new("/bin/launchctl").args(args).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("launchctl {}: {}", args[0], text.trim()))
    }
}

/// What launchd runs at login: this copy of padkit.app.
fn agent_plist(exe: &str, log: &str) -> String {
    let xml = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (exe, log) = (xml(exe), xml(log));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- padkit at login. "padkit stop" removes this. -->
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe}</string>
    <string>agent</string>
    <string>--log</string>
    <string>{log}</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Interactive</string>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#
    )
}

/// A disk image, or the hidden copy macOS runs a fresh download from. Neither
/// is there at the next login, so the agent must not be registered from one.
fn on_read_only_disk(path: &str) -> bool {
    let Ok(path) = std::ffi::CString::new(path) else { return true };
    unsafe {
        let mut fs: libc::statfs = std::mem::zeroed();
        libc::statfs(path.as_ptr(), &mut fs) != 0 || fs.f_flags & libc::MNT_RDONLY as u32 != 0
    }
}

/// Runs the agent now and at every login.
pub fn start_agent() -> Result<(), String> {
    let exe = std::env::current_exe().and_then(|e| e.canonicalize()).map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().into_owned();
    if on_read_only_disk(&exe) {
        return Err("Move padkit to your Applications folder, then open it from there.".into());
    }
    let plist = launch_agent();
    let domain = format!("gui/{}", unsafe { libc::getuid() });
    let service = format!("{domain}/{LABEL}");
    if exe.contains(".app/Contents/MacOS/") {
        let logs = crate::paths::home().join("Library/Logs");
        let wanted = agent_plist(&exe, &logs.join("padkit.log").to_string_lossy());
        if std::fs::read_to_string(&plist).ok().as_ref() != Some(&wanted) {
            let write = || {
                std::fs::create_dir_all(&logs)?;
                std::fs::create_dir_all(plist.parent().unwrap_or(&plist))?;
                std::fs::write(&plist, wanted)
            };
            write().map_err(|e| format!("{}: {e}", plist.display()))?;
            let _ = launchctl(&["bootout", &service]);
        }
    } else if !plist.exists() {
        return Err("Not installed: run scripts/install-macos.sh, or 'padkit agent' in a terminal.".into());
    }
    let _ = launchctl(&["enable", &service]);
    // bootout returns before the old agent is gone, and until then this fails.
    let mut last = Ok(());
    for _ in 0..20 {
        if launchctl(&["kickstart", &service]).is_ok() {
            return Ok(());
        }
        last = launchctl(&["bootstrap", &domain, &plist.to_string_lossy()]);
        if last.is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    last
}

/// Stops the agent, and it no longer starts at login.
pub fn stop_agent() -> Result<(), String> {
    let _ = launchctl(&["bootout", &format!("gui/{}/{LABEL}", unsafe { libc::getuid() })]);
    match std::fs::remove_file(launch_agent()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// The sidebar runs up behind the window's buttons, as in the system's apps.
pub fn dress_window(window: *mut sdl3_sys::everything::SDL_Window) {
    use sdl3_sys::everything::*;
    const FULL_SIZE_CONTENT: usize = 1 << 15;
    unsafe {
        let w = SDL_GetPointerProperty(
            SDL_GetWindowProperties(window),
            SDL_PROP_WINDOW_COCOA_WINDOW_POINTER,
            std::ptr::null_mut(),
        );
        let w = w as *mut AnyObject;
        if w.is_null() {
            return;
        }
        let mask: usize = msg_send![w, styleMask];
        let _: () = msg_send![w, setStyleMask: mask | FULL_SIZE_CONTENT];
        let _: () = msg_send![w, setTitlebarAppearsTransparent: true];
        let _: () = msg_send![w, setTitleVisibility: 1isize];
        let name = objc2::ffi::objc_getClass(c"NSAppearance".as_ptr()) as *const AnyObject;
        let dark = core_foundation::string::CFString::new("NSAppearanceNameDarkAqua");
        use core_foundation::base::TCFType;
        let look: *mut AnyObject =
            msg_send![name, appearanceNamed: dark.as_concrete_TypeRef() as *const AnyObject];
        let _: () = msg_send![w, setAppearance: look];
    }
}

pub fn diagnostics() -> Vec<String> {
    let mut v = vec![permission_summary()];
    v.extend(permission_help().into_iter().map(|h| format!("  {h}")));
    if let Some(w) = steam_warning() {
        v.push(format!("warning: {w}"));
    }
    let valve = valve_devices();
    v.push(format!(
        "macOS lists: {}",
        if valve.is_empty() { "no Valve HID device".into() } else { valve.join(", ") }
    ));
    v
}

/// argv[0] of a process (KERN_PROCARGS2). Wine games carry their Windows path here.
fn argv0(pid: i32) -> Option<String> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = 0usize;
    unsafe {
        if libc::sysctl(mib.as_mut_ptr(), 3, std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) != 0
            || size <= 4
        {
            return None;
        }
        let mut buf = vec![0u8; size];
        if libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        let b = &buf[..size];
        let mut i = 4;
        while i < b.len() && b[i] != 0 {
            i += 1; // exec path
        }
        while i < b.len() && b[i] == 0 {
            i += 1; // padding
        }
        let start = i;
        while i < b.len() && b[i] != 0 {
            i += 1;
        }
        (i > start).then(|| String::from_utf8_lossy(&b[start..i]).into_owned())
    }
}

fn is_entitled() -> bool {
    unsafe {
        let task = Owned(SecTaskCreateFromSelf(std::ptr::null_mut()));
        if task.0.is_null() {
            return false;
        }
        let name = CFString::from_static_string("com.apple.developer.hid.virtual.device");
        let v = SecTaskCopyValueForEntitlement(task.0, name.as_concrete_TypeRef(), std::ptr::null_mut());
        if v.is_null() {
            return false;
        }
        let v = CFType::wrap_under_create_rule(v as _);
        v.downcast::<CFBoolean>().is_some_and(bool::from)
    }
}

// MARK: Virtual pad

type GetReport = RcBlock<dyn Fn(u32, u32, *mut u8, *mut isize) -> i32>;
type SetReport = RcBlock<dyn Fn(u32, u32, *const u8, isize) -> i32>;

/// A virtual Xbox Wireless Controller (045E:0B13, as over Bluetooth) that
/// games see through GameController. macOS lets only a process signed with
/// com.apple.developer.hid.virtual.device make one, and a self-signed app
/// may carry it only while SIP and AMFI are off.
struct VPad {
    device: Ref,
    last: Arc<Mutex<[u8; 17]>>,
    sent_at: Instant,
    rumble: Arc<Mutex<Option<(u16, u16, u32)>>>,
    // The blocks must outlive the device.
    _blocks: (GetReport, SetReport),
}

impl VPad {
    fn create() -> Result<VPad, String> {
        if !is_entitled() {
            return Err("padkit.app is not signed with the virtual HID entitlement (needs SIP and AMFI off, then scripts/install-macos.sh)".into());
        }
        let s = |k: &'static str| CFString::from_static_string(k).as_CFType();
        let n = |v: i32| CFNumber::from(v).as_CFType();
        let props = CFDictionary::from_CFType_pairs(&[
            (s("ReportDescriptor"), CFData::from_buffer(&xbox::DESCRIPTOR).as_CFType()),
            (s("VendorID"), n(xbox::VENDOR_ID as i32)),
            (s("ProductID"), n(xbox::PRODUCT_ID as i32)),
            (s("VersionNumber"), n(0x0517)),
            (s("Product"), CFString::new("Xbox Wireless Controller").as_CFType()),
            (s("Manufacturer"), CFString::new("Microsoft").as_CFType()),
            (s("SerialNumber"), CFString::new("padkit-virtual-pad").as_CFType()),
            (s("Transport"), CFString::new("Bluetooth Low Energy").as_CFType()),
            (s("CountryCode"), n(0)),
            (s("PrimaryUsagePage"), n(0x01)),
            (s("PrimaryUsage"), n(0x05)),
        ]);
        let device = unsafe {
            IOHIDUserDeviceCreateWithProperties(std::ptr::null_mut(), props.as_concrete_TypeRef() as Ref, 0)
        };
        if device.is_null() {
            return Err("macOS refused to create the virtual pad (are SIP and AMFI off?)".into());
        }
        let last = Arc::new(Mutex::new(xbox::encode(&PadState::default())));
        let rumble = Arc::new(Mutex::new(None));
        let l = last.clone();
        let get = RcBlock::new(move |ty: u32, id: u32, bytes: *mut u8, len: *mut isize| -> i32 {
            const UNSUPPORTED: i32 = 0xE00002C7u32 as i32;
            // kIOHIDReportTypeInput is 0.
            if ty != 0 || id != 1 || bytes.is_null() || len.is_null() {
                return UNSUPPORTED;
            }
            let r = *l.lock().unwrap();
            unsafe {
                let n = r.len().min(*len as usize);
                std::ptr::copy_nonoverlapping(r.as_ptr(), bytes, n);
                *len = n as isize;
            }
            0
        });
        let rb = rumble.clone();
        let set = RcBlock::new(move |_ty: u32, id: u32, bytes: *const u8, len: isize| -> i32 {
            if bytes.is_null() || len <= 0 {
                return 0;
            }
            let mut report = unsafe { std::slice::from_raw_parts(bytes, len as usize) }.to_vec();
            if id == 3 && report.first() != Some(&3) {
                report.insert(0, 3);
            }
            if report.first() == Some(&3) {
                if let Some(r) = xbox::rumble(&report) {
                    *rb.lock().unwrap() = Some(r);
                }
            }
            0
        });
        unsafe {
            IOHIDUserDeviceRegisterGetReportBlock(device, RcBlock::as_ptr(&get) as Ref);
            IOHIDUserDeviceRegisterSetReportBlock(device, RcBlock::as_ptr(&set) as Ref);
            IOHIDUserDeviceSetDispatchQueue(
                device,
                dispatch_queue_create(c"padkit.vpad".as_ptr(), std::ptr::null_mut()),
            );
            IOHIDUserDeviceActivate(device);
        }
        let mut p = VPad { device, last, sent_at: Instant::now(), rumble, _blocks: (get, set) };
        p.send(&PadState::default(), true);
        Ok(p)
    }

    /// Sends the state when it changed, and twice a second regardless.
    fn send(&mut self, s: &PadState, force: bool) {
        let r = xbox::encode(s);
        let mut last = self.last.lock().unwrap();
        if !force && r == *last && self.sent_at.elapsed() < Duration::from_millis(500) {
            return;
        }
        *last = r;
        drop(last);
        self.sent_at = Instant::now();
        unsafe {
            IOHIDUserDeviceHandleReportWithTimeStamp(
                self.device,
                mach_absolute_time(),
                r.as_ptr(),
                r.len() as isize,
            );
        }
    }
}

impl Drop for VPad {
    fn drop(&mut self) {
        self.send(&PadState::default(), true);
        unsafe {
            IOHIDUserDeviceCancel(self.device);
            CFRelease(self.device);
        }
    }
}

// MARK: The backend

pub struct Mac {
    live: bool,
    source: Ref,
    key_count: BTreeMap<u16, u32>,
    mouse_down: BTreeSet<u32>,
    /// The key that repeats while held, and when it next does.
    repeat: Option<(u16, Instant)>,
    rest: (f64, f64),
    scroll_rest: (f64, f64),
    last_click: (u32, Instant, CGPoint, i64),
    front_frame: Option<(CGRect, Instant, i32)>,
    pad: Option<VPad>,
    pad_error: Option<String>,
    /// Serves Wine games while there is no system-wide pad.
    wine_pad: Option<WinePad>,
    // Asking for permissions, one at a time.
    perm_step: u8,
    perm_checked: Instant,
    asked_input_monitoring: bool,
    _activity: Option<Retained<AnyObject>>,
}

impl Mac {
    pub fn new(live: bool) -> Mac {
        let source = unsafe {
            let s = CGEventSourceCreate(1); // HID system state
                                            // Keep the real trackpad and keyboard working while we post.
            if !s.is_null() {
                CGEventSourceSetLocalEventsSuppressionInterval(s, 0.0);
            }
            s
        };
        // A background process gets App Nap'd; the tick loop must not be.
        let activity = live.then(|| unsafe {
            let info: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
            let reason: Retained<AnyObject> =
                msg_send![class!(NSString), stringWithUTF8String: c"reading the controller".as_ptr()];
            // NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical
            let opts: u64 = (0x00FF_FFFF & !(1u64 << 20)) | 0xFF_0000_0000;
            let token: Retained<AnyObject> =
                msg_send![&*info, beginActivityWithOptions: opts, reason: &*reason];
            token
        });
        if live {
            crate::log(&permission_summary());
            if let Some(w) = steam_warning() {
                crate::log(&w);
            }
        }
        Mac {
            live,
            source,
            key_count: BTreeMap::new(),
            mouse_down: BTreeSet::new(),
            repeat: None,
            rest: (0.0, 0.0),
            scroll_rest: (0.0, 0.0),
            last_click: (u32::MAX, Instant::now(), CGPoint::default(), 0),
            front_frame: None,
            pad: None,
            pad_error: None,
            wine_pad: None,
            perm_step: u8::MAX,
            perm_checked: Instant::now() - Duration::from_secs(10),
            asked_input_monitoring: false,
            _activity: activity,
        }
    }

    fn flags(&self) -> u64 {
        self.key_count
            .iter()
            .filter(|(c, n)| **n > 0 && **c != 0x39)
            .filter_map(|(c, _)| modifier_flag(*c))
            .fold(0, |a, f| a | f)
    }

    fn post(&self, e: Ref) {
        if e.is_null() {
            return;
        }
        let e = Owned(e);
        unsafe {
            CGEventSetFlags(e.0, self.flags());
            CGEventPost(HID_TAP, e.0);
        }
    }

    // Keys

    fn press(&mut self, a: Act, down: bool) {
        let key = match a {
            Act::Mouse(m) => return self.mouse_button(m as u32, down),
            Act::Key(k) => k.mac(),
            _ => None,
        };
        let code = match key {
            Some(MacKey::Media(m)) => return self.media_key(m, down),
            Some(MacKey::Code(c)) => c,
            None => return,
        };
        let n = self.key_count.get(&code).copied().unwrap_or(0);
        self.key_count.insert(code, if down { n + 1 } else { n.saturating_sub(1) });
        if (down && n == 0) || (!down && n == 1) {
            self.post_key(code, down);
        }
    }

    fn post_key(&mut self, code: u16, down: bool) {
        if !self.live {
            return crate::log(&format!("key {code:#x} {}", if down { "down" } else { "up" }));
        }
        if down && modifier_flag(code).is_none() {
            self.repeat = Some((code, Instant::now() + repeat_time(true)));
        } else if self.repeat.is_some_and(|(c, _)| c == code) {
            self.repeat = None;
        }
        unsafe {
            let e = CGEventCreateKeyboardEvent(self.source, code, down);
            if !e.is_null() && modifier_flag(code).is_some() {
                CGEventSetType(e, FLAGS_CHANGED);
            }
            self.post(e);
        }
    }

    /// macOS repeats held keys in the keyboard driver, so posted ones have to
    /// repeat themselves: the last key pressed, at the user's own rate.
    fn repeat_key(&mut self) {
        let Some((code, at)) = self.repeat else {
            return;
        };
        if Instant::now() < at {
            return;
        }
        self.repeat = Some((code, Instant::now() + repeat_time(false)));
        unsafe {
            let e = CGEventCreateKeyboardEvent(self.source, code, true);
            if !e.is_null() {
                CGEventSetIntegerValueField(e, AUTOREPEAT, 1);
            }
            self.post(e);
        }
    }

    /// Volume, play/pause and friends: NX_SYSDEFINED with subtype 8.
    fn media_key(&self, key: i32, down: bool) {
        if !self.live {
            return crate::log(&format!("media {key} {}", if down { "down" } else { "up" }));
        }
        let state: isize = if down { 0xA } else { 0xB };
        autoreleasepool(|_| unsafe {
            let ev: Option<Retained<AnyObject>> = msg_send![
                class!(NSEvent),
                otherEventWithType: 14usize, // NSEventTypeSystemDefined
                location: CGPoint::default(),
                modifierFlags: (state << 8) as usize,
                timestamp: 0.0f64,
                windowNumber: 0isize,
                context: std::ptr::null_mut::<AnyObject>(),
                subtype: 8i16,
                data1: ((key as isize) << 16) | (state << 8),
                data2: -1isize
            ];
            if let Some(ev) = ev {
                let cg: EventRef = msg_send![&*ev, CGEvent];
                if !cg.0.is_null() {
                    CGEventPost(HID_TAP, cg.0);
                }
            }
        });
    }

    // Mouse

    fn cursor(&self) -> CGPoint {
        unsafe {
            let e = Owned(CGEventCreate(std::ptr::null_mut()));
            if e.0.is_null() {
                CGPoint::default()
            } else {
                CGEventGetLocation(e.0)
            }
        }
    }

    /// Keeps the pointer on a display: off every display, it stays on the
    /// one it was on.
    fn clamp(p: CGPoint, old: CGPoint) -> CGPoint {
        let mut ids = [0u32; 16];
        let mut count = 0u32;
        unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count) };
        let rects: Vec<CGRect> =
            ids[..count as usize].iter().map(|&d| unsafe { CGDisplayBounds(d) }).collect();
        if rects.iter().any(|r| r.contains(p)) {
            return p;
        }
        let Some(r) = rects.iter().find(|r| r.contains(old)).or(rects.first()) else {
            return p;
        };
        CGPoint { x: p.x.clamp(r.x, r.x + r.w - 1.0), y: p.y.clamp(r.y, r.y + r.h - 1.0) }
    }

    fn move_by(&mut self, dx: f64, dy: f64) {
        let (x, y) = (self.rest.0 + dx, self.rest.1 + dy);
        let (ix, iy) = (x.trunc(), y.trunc());
        self.rest = (x - ix, y - iy);
        if (ix == 0.0 && iy == 0.0) || !self.live {
            return;
        }
        let old = self.cursor();
        self.move_to(Self::clamp(CGPoint { x: old.x + ix, y: old.y + iy }, old), ix, iy);
    }

    /// Posts a move (a drag while a button is down) with the delta fields
    /// set, which games that hide the cursor read instead of the position.
    fn move_to(&self, to: CGPoint, dx: f64, dy: f64) {
        let (ty, button) = if self.mouse_down.contains(&0) {
            (LEFT_DRAGGED, 0)
        } else if self.mouse_down.contains(&1) {
            (RIGHT_DRAGGED, 1)
        } else if let Some(&b) = self.mouse_down.iter().next() {
            (OTHER_DRAGGED, b)
        } else {
            (MOVED, 0)
        };
        unsafe {
            let e = CGEventCreateMouseEvent(self.source, ty, to, button);
            if !e.is_null() {
                CGEventSetIntegerValueField(e, DELTA_X, dx as i64);
                CGEventSetIntegerValueField(e, DELTA_Y, dy as i64);
            }
            self.post(e);
        }
    }

    /// The front app's largest normal window, in global top-left
    /// coordinates; the main display if it has none. Asked at most every
    /// half second.
    fn front_window(&mut self) -> CGRect {
        let pid = front_pid();
        if let Some((r, at, p)) = self.front_frame {
            if p == pid && at.elapsed() < Duration::from_millis(500) {
                return r;
            }
        }
        let mut best: Option<CGRect> = None;
        unsafe {
            let list = CGWindowListCopyWindowInfo(1 | 16, 0); // on screen only, no desktop
            if !list.is_null() {
                let list: CFArray<CFDictionary<CFString, CFType>> =
                    CFArray::wrap_under_create_rule(list as _);
                let num = |d: &CFDictionary<CFString, CFType>, k: CFStringRef| {
                    d.find(k).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_i64())
                };
                for w in list.iter() {
                    if num(&w, kCGWindowOwnerPID) != Some(pid as i64) || num(&w, kCGWindowLayer) != Some(0) {
                        continue;
                    }
                    let Some(b) = w.find(kCGWindowBounds) else {
                        continue;
                    };
                    let mut r = CGRect::default();
                    if CGRectMakeWithDictionaryRepresentation(b.as_CFTypeRef() as Ref, &mut r)
                        && best.is_none_or(|o| r.w * r.h > o.w * o.h)
                    {
                        best = Some(r);
                    }
                }
            }
        }
        let r = match best {
            Some(r) if r.w >= 100.0 => r,
            _ => unsafe { CGDisplayBounds(CGMainDisplayID()) },
        };
        self.front_frame = Some((r, Instant::now(), pid));
        r
    }

    /// The ring: the pointer goes straight to a point in the front window.
    fn place(&mut self, cx: f64, cy: f64, dx: f64, dy: f64) {
        if !self.live {
            return crate::log(&format!("place {cx:.2},{cy:.2} {dx:+.3},{dy:+.3}"));
        }
        let w = self.front_window();
        let to = CGPoint {
            x: (w.x + cx * w.w + dx * w.h).clamp(w.x + 2.0, w.x + w.w - 3.0),
            y: (w.y + cy * w.h + dy * w.h).clamp(w.y + 2.0, w.y + w.h - 3.0),
        };
        let old = self.cursor();
        self.rest = (0.0, 0.0);
        self.move_to(Self::clamp(to, old), (to.x - old.x).round(), (to.y - old.y).round());
    }

    fn mouse_button(&mut self, b: u32, down: bool) {
        if down {
            self.mouse_down.insert(b);
        } else {
            self.mouse_down.remove(&b);
        }
        if !self.live {
            return crate::log(&format!("mouse {b} {}", if down { "down" } else { "up" }));
        }
        let at = self.cursor();
        let ty = match (b, down) {
            (0, true) => LEFT_DOWN,
            (0, false) => LEFT_UP,
            (1, true) => RIGHT_DOWN,
            (1, false) => RIGHT_UP,
            (_, true) => OTHER_DOWN,
            (_, false) => OTHER_UP,
        };
        if down {
            // Double clicks: same button, near, within the system's interval.
            let interval: f64 = unsafe { msg_send![class!(NSEvent), doubleClickInterval] };
            let (lb, lt, lp, lc) = self.last_click;
            let near = (at.x - lp.x).hypot(at.y - lp.y) < 5.0;
            let count = if lb == b && near && lt.elapsed().as_secs_f64() < interval { lc + 1 } else { 1 };
            self.last_click = (b, Instant::now(), at, count);
        }
        unsafe {
            let e = CGEventCreateMouseEvent(self.source, ty, at, b);
            if !e.is_null() {
                CGEventSetIntegerValueField(e, CLICK_STATE, self.last_click.3);
                if b >= 2 {
                    CGEventSetIntegerValueField(e, BUTTON_NUMBER, b as i64);
                }
            }
            self.post(e);
        }
    }

    fn scroll(&mut self, dx: f64, dy: f64) {
        let (x, y) = (self.scroll_rest.0 + dx, self.scroll_rest.1 + dy);
        let (ix, iy) = (x.trunc(), y.trunc());
        self.scroll_rest = (x - ix, y - iy);
        if (ix == 0.0 && iy == 0.0) || !self.live {
            return;
        }
        unsafe {
            let e = CGEventCreateScrollWheelEvent2(self.source, 0, 2, iy as i32, ix as i32, 0); // pixels
            if !e.is_null() {
                CGEventSetIntegerValueField(e, SCROLL_CONTINUOUS, 1);
            }
            self.post(e);
        }
    }

    // System actions

    fn system(&mut self, s: System) {
        crate::log(&format!("action {}", s.name()));
        if !self.live {
            return;
        }
        let dock = |name: &'static str| unsafe {
            CoreDockSendNotification(CFString::from_static_string(name).as_concrete_TypeRef(), 0);
        };
        match s {
            System::Overview => dock("com.apple.expose.awake"),
            System::ShowDesktop => dock("com.apple.showdesktop.awake"),
            System::AppWindows => dock("com.apple.expose.front.awake"),
            _ => {
                let keys: Vec<Act> = s
                    .keys(Platform::Mac)
                    .into_iter()
                    .flatten()
                    .filter_map(|k| Key::parse(k, Platform::Mac))
                    .map(Act::Key)
                    .collect();
                for k in &keys {
                    self.press(*k, true);
                }
                for k in keys.iter().rev() {
                    self.press(*k, false);
                }
            }
        }
    }

    // Permissions

    /// Pressing keys first, then Input Monitoring once that is on, so two
    /// System Settings prompts never race. Checked once a second.
    fn ask_permissions(&mut self) {
        if !self.live || self.perm_step == 2 || self.perm_checked.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.perm_checked = Instant::now();
        // One dialog at a time: two at once cover each other. Posting events
        // normally comes with the first one, but a running process may not see
        // that until it restarts (after step 1), so it is asked for last.
        let next = if !accessibility() {
            0
        } else if !input_monitoring() {
            1
        } else if !post_events()
            && !(self.asked_input_monitoring && std::env::var("XPC_SERVICE_NAME").as_deref() == Ok(LABEL))
        {
            3
        } else {
            2
        };
        if next == self.perm_step {
            return;
        }
        let first = self.perm_step == u8::MAX;
        self.perm_step = next;
        match next {
            0 => {
                crate::log(&format!("asking to press keys: {}", control_help()));
                unsafe {
                    let opts = CFDictionary::from_CFType_pairs(&[(
                        CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt).as_CFType(),
                        CFBoolean::true_value().as_CFType(),
                    )]);
                    AXIsProcessTrustedWithOptions(opts.as_concrete_TypeRef() as Ref);
                }
            }
            3 => {
                crate::log("asking to post events (part of the same permission)");
                unsafe { CGRequestPostEventAccess() };
            }
            1 => {
                crate::log("asking for Input Monitoring: System Settings > Privacy & Security > Input Monitoring, turn padkit on");
                self.asked_input_monitoring = true;
                unsafe { IOHIDRequestAccess(1) }; // kIOHIDRequestTypeListenEvent
            }
            _ => {
                if !first {
                    crate::log(&permission_summary());
                }
                // Restart the LaunchAgent so macOS applies the grant to a fresh process.
                if self.asked_input_monitoring && std::env::var("XPC_SERVICE_NAME").as_deref() == Ok(LABEL) {
                    crate::log("Input Monitoring granted; restarting to open the controller");
                    std::process::exit(75);
                }
            }
        }
    }
}

/// The keyboard settings' delay until a key repeats, or the time between
/// repeats. "Off" is a very long delay.
fn repeat_time(first: bool) -> Duration {
    let s: f64 = unsafe {
        if first {
            msg_send![class!(NSEvent), keyRepeatDelay]
        } else {
            msg_send![class!(NSEvent), keyRepeatInterval]
        }
    };
    Duration::from_secs_f64(if s.is_finite() { s.clamp(0.015, 86400.0) } else { 86400.0 })
}

fn front_app_object() -> Option<Retained<AnyObject>> {
    unsafe {
        // NSWorkspace learns about app switches on the main run loop, which
        // the agent's tick loop does not otherwise run.
        core_foundation::runloop::CFRunLoop::run_in_mode(
            core_foundation::runloop::kCFRunLoopDefaultMode,
            Duration::ZERO,
            true,
        );
        let ws: Retained<AnyObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
        msg_send![&*ws, frontmostApplication]
    }
}

/// The App Store category in a bundle's Info.plist.
fn category(url: Option<Retained<AnyObject>>) -> Option<String> {
    let url = url?;
    unsafe {
        let bundle: Option<Retained<AnyObject>> = msg_send![class!(NSBundle), bundleWithURL: &*url];
        let key: Retained<AnyObject> =
            msg_send![class!(NSString), stringWithUTF8String: c"LSApplicationCategoryType".as_ptr()];
        nsstring(msg_send![&*bundle?, objectForInfoDictionaryKey: &*key])
    }
}

fn front_pid() -> i32 {
    autoreleasepool(|_| front_app_object().map_or(0, |a| unsafe { msg_send![&*a, processIdentifier] }))
}

impl Backend for Mac {
    fn platform(&self) -> Platform {
        Platform::Mac
    }

    fn perform(&mut self, outs: &[Output]) {
        for o in outs {
            match o {
                Output::Down(a) => self.press(*a, true),
                Output::Up(a) => self.press(*a, false),
                Output::System(s) => self.system(*s),
                Output::Move(dx, dy) => self.move_by(*dx, *dy),
                Output::Scroll(dx, dy) => self.scroll(*dx, *dy),
                Output::Notch(n) if self.live => unsafe {
                    self.post(CGEventCreateScrollWheelEvent2(self.source, 1, 1, *n, 0, 0))
                    // lines
                },
                Output::Notch(_) => {}
                Output::Place { cx, cy, dx, dy } => self.place(*cx, *cy, *dx, *dy),
            }
        }
        self.repeat_key();
    }

    fn release_everything(&mut self) {
        let keys: Vec<u16> = self.key_count.iter().filter(|(_, n)| **n > 0).map(|(c, _)| *c).collect();
        // Plain keys before modifiers.
        let (modifiers, plain): (Vec<u16>, Vec<u16>) =
            keys.into_iter().partition(|c| modifier_flag(*c).is_some());
        for c in plain.into_iter().chain(modifiers) {
            self.key_count.insert(c, 0);
            self.post_key(c, false);
        }
        let buttons: Vec<u32> = self.mouse_down.iter().copied().collect();
        for b in buttons {
            self.mouse_button(b, false);
        }
    }

    fn front_app(&mut self) -> Option<AppInfo> {
        autoreleasepool(|_| unsafe {
            let app = front_app_object()?;
            let pid: i32 = msg_send![&*app, processIdentifier];
            let windows_path = argv0(pid).filter(|a| a.get(1..3) == Some(":\\"));
            Some(AppInfo {
                bundle_id: nsstring(msg_send![&*app, bundleIdentifier]),
                bundle_path: url_path(msg_send![&*app, bundleURL]),
                executable_path: url_path(msg_send![&*app, executableURL]),
                windows_path,
                name: nsstring(msg_send![&*app, localizedName]),
                category: category(msg_send![&*app, bundleURL]),
            })
        })
    }

    fn set_pad_enabled(&mut self, on: bool) {
        if on && self.pad.is_none() && self.live {
            match VPad::create() {
                Ok(p) => {
                    self.pad = Some(p);
                    self.pad_error = None;
                    self.wine_pad = None; // Wine sees the real one; two would double every input
                    crate::log("virtual pad: Xbox Wireless Controller (045E:0B13) created");
                }
                Err(e) => {
                    if self.pad_error.as_deref() != Some(e.as_str()) {
                        crate::log(&format!("virtual pad unavailable: {e}"));
                    }
                    self.pad_error = Some(e);
                    if self.wine_pad.is_none() {
                        match WinePad::new(&wine_pad::socket_path()) {
                            Ok(w) => self.wine_pad = Some(w),
                            Err(e) => crate::log(&format!("Wine pad unavailable: {e}")),
                        }
                    }
                }
            }
        } else if !on {
            self.wine_pad = None;
            if self.pad.take().is_some() {
                crate::log("virtual pad removed");
            }
        }
    }

    fn pad(&mut self, state: &PadState) {
        if let Some(p) = self.pad.as_mut() {
            p.send(state, false);
        }
        if let Some(w) = self.wine_pad.as_mut() {
            if w.send(state) {
                crate::log(&format!("Wine pad: {} connected", w.connected()));
            }
        }
    }

    fn rumble(&mut self) -> Option<(u16, u16, u32)> {
        if let Some(w) = self.wine_pad.as_mut() {
            return w.rumble();
        }
        self.pad.as_ref()?.rumble.lock().unwrap().take()
    }

    fn own_pad(&self) -> Option<(u16, u16)> {
        // A real one has the same ids, so only when there can be a virtual one.
        is_entitled().then_some((xbox::VENDOR_ID as u16, xbox::PRODUCT_ID as u16))
    }

    fn permissions_pending(&mut self) -> bool {
        self.ask_permissions();
        self.live && self.perm_step != 2
    }

    fn needs(&self) -> Vec<String> {
        permission_help()
    }

    fn warnings(&self) -> Vec<String> {
        steam_warning().into_iter().collect()
    }

    fn status(&self) -> Vec<String> {
        let mut s = vec![match (&self.pad, &self.pad_error) {
            (Some(_), _) => "virtual pad: Xbox Wireless Controller (IOHIDUserDevice)".into(),
            (None, Some(e)) => format!("virtual pad: unavailable: {e}"),
            (None, None) => "virtual pad: off".into(),
        }];
        if let Some(w) = &self.wine_pad {
            s.push(match w.connected() {
                0 => {
                    "Wine pad: waiting for a Wine game (scripts/install-wine-pad.sh sets up a wrapper)".into()
                }
                n => format!("Wine pad: connected to {n} Wine session{}", if n == 1 { "" } else { "s" }),
            });
        }
        s.push(permission_summary());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::seal;

    #[test]
    fn each_macos_names_its_own_list() {
        let pane = |v: &str| control_pane(parse_version(v));
        assert_eq!(pane("13.0"), "Accessibility");
        assert_eq!(pane("26.4.1\0"), "Accessibility");
        assert_eq!(pane("27.0"), "Device Control and Data Access");
        assert_eq!(pane("27.2.1\0"), "Device Control and Data Access");
        assert_eq!(pane("27.3\0"), "System & App Protection Override");
        assert_eq!(pane("28.0"), "System & App Protection Override");
        assert_eq!(pane(""), "System & App Protection Override", "unreadable");
        assert_ne!(macos_version().0, u32::MAX, "this Mac's version can be read");
    }

    /// Everything the agent asks of macOS, from inside the seal. It moves the
    /// pointer and flashes Mission Control, and its terminal needs the same
    /// permissions as padkit, so run it by hand:
    /// `cargo test sealed_agent_works -- --ignored --nocapture`
    #[test]
    fn a_disk_image_is_no_place_to_install_from() {
        // The system's own volume is read-only, like a disk image.
        assert!(on_read_only_disk("/bin/ls"));
        assert!(on_read_only_disk("/not/there"));
        assert!(!on_read_only_disk(&std::env::current_exe().unwrap().to_string_lossy()));
    }

    #[test]
    #[ignore = "moves the pointer; needs padkit's permissions"]
    fn sealed_agent_works() {
        let mut input = crate::input::Input::new();
        let devices = openable_devices();
        assert!(devices > 0, "some HID device can be opened before the seal");
        seal::seal(seal::Role::Agent, &[], &[]).unwrap();
        assert_eq!(openable_devices(), devices, "HID devices after the seal");
        println!("HID devices: {devices}");
        input.start(None).unwrap();
        for _ in 0..100 {
            input.pump();
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("controller: {}", input.describe());
        println!("{}", crate::input::list_open());

        let mut mac = Mac::new(true);
        let front = mac.front_app().expect("the app in front");
        println!("front: {front:?}");
        println!("warnings: {:?}, {:?}", mac.warnings(), valve_devices());
        let press = |mac: &mut Mac, keys: &[&str]| {
            let acts: Vec<Act> =
                keys.iter().map(|k| Act::Key(Key::parse(k, Platform::Mac).unwrap())).collect();
            mac.perform(&acts.iter().map(|a| Output::Down(*a)).collect::<Vec<_>>());
            mac.perform(&acts.iter().rev().map(|a| Output::Up(*a)).collect::<Vec<_>>());
        };
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));

        let was = mac.cursor();
        let by = if was.x > 400.0 { -100.0 } else { 100.0 };
        mac.perform(&[Output::Move(by, 0.0)]);
        wait(100);
        let now = mac.cursor();
        assert!((now.x - was.x - by).abs() < 3.0, "the pointer went from {was:?} to {now:?}");
        mac.perform(&[Output::Move(-by, 0.0), Output::Scroll(0.0, 1.0)]);
        mac.perform(&[Output::Place { cx: 0.5, cy: 0.5, dx: 0.0, dy: 0.0 }]);
        press(&mut mac, &["Shift"]);
        mac.media_key(7, true);
        mac.media_key(7, false);
        wait(200);
        mac.media_key(7, true);
        mac.media_key(7, false);
        mac.system(System::Overview);
        wait(1200);
        mac.system(System::Overview);
        mac.set_pad_enabled(true);
        println!("{}", mac.status().join("\n"));
        assert!(repeat_time(true) < Duration::from_secs(86401));
    }
}
