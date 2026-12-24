//! Linux: a keyboard, a mouse and an Xbox pad made with uinput, so every
//! desktop and every game sees them, X11 or Wayland. The app in front comes
//! from X11, where games live: Wine, Proton and nearly every native one, under
//! a Wayland desktop too. A native Wayland window can't be named this way, so
//! it gets the default profile.

use super::Backend;
use padkit_core::action::{Act, Key, MouseButton, PadButton};
use padkit_core::{AppInfo, Output, PadState, Platform};
use std::collections::BTreeSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

/// The virtual pad: an Xbox 360 pad's second revision, which every game knows
/// and nobody plugs in, so padkit can tell its own pad from a real one.
const OWN_PAD: (u16, u16) = (0x045E, 0x028F);

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const EV_FF: u16 = 0x15;
const EV_UINPUT: u16 = 0x101;
const REL: [u16; 6] = [0, 1, 6, 8, 11, 12]; // X Y HWHEEL WHEEL WHEEL_HI_RES HWHEEL_HI_RES
const FF_RUMBLE: u16 = 0x50;

/// Linux's hi-res wheel counts 120 a notch; a notch scrolls about 53 pixels.
const WHEEL_PER_PIXEL: f64 = 120.0 / 53.0;

// ── uinput ──────────────────────────────────────────────────────────────

const fn ioc(dir: u64, nr: u64, size: usize) -> u64 {
    dir << 30 | (size as u64) << 16 | (b'U' as u64) << 8 | nr
}
const W: u64 = 1;
const RW: u64 = 3;
const UI_DEV_CREATE: u64 = ioc(0, 1, 0);
const UI_DEV_SETUP: u64 = ioc(W, 3, std::mem::size_of::<Setup>());
const UI_ABS_SETUP: u64 = ioc(W, 4, std::mem::size_of::<AbsSetup>());
const UI_SET_EVBIT: u64 = ioc(W, 100, 4);
const UI_SET_KEYBIT: u64 = ioc(W, 101, 4);
const UI_SET_RELBIT: u64 = ioc(W, 102, 4);
const UI_SET_FFBIT: u64 = ioc(W, 107, 4);
const UI_BEGIN_FF_UPLOAD: u64 = ioc(RW, 200, std::mem::size_of::<FfUpload>());
const UI_END_FF_UPLOAD: u64 = ioc(W, 201, std::mem::size_of::<FfUpload>());
const UI_BEGIN_FF_ERASE: u64 = ioc(RW, 202, 12);
const UI_END_FF_ERASE: u64 = ioc(W, 203, 12);

#[repr(C)]
struct Setup {
    bus: u16,
    vendor: u16,
    product: u16,
    version: u16,
    name: [u8; 80],
    ff_effects_max: u32,
}

#[repr(C)]
struct AbsSetup {
    code: u16,
    value: i32,
    min: i32,
    max: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

/// struct ff_effect, as far as rumble goes; the rest of its union is 28 bytes.
#[repr(C, align(8))]
#[derive(Clone, Copy, Default)]
struct FfEffect {
    kind: u16,
    id: i16,
    direction: u16,
    trigger: [u16; 2],
    length: u16,
    delay: u16,
    _pad: u16,
    strong: u16,
    weak: u16,
    _rest: [u32; 7],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FfUpload {
    request: u32,
    result: i32,
    effect: FfEffect,
    old: FfEffect,
}

const _: () = assert!(std::mem::size_of::<FfEffect>() == 48 && std::mem::size_of::<FfUpload>() == 104);
const _: () = assert!(std::mem::size_of::<Setup>() == 92 && std::mem::size_of::<AbsSetup>() == 28);

/// One virtual device. Closing the file takes it away.
struct Device(File);

/// (code, min, max)
type Abs = (u16, i32, i32);

impl Device {
    fn create(
        name: &str,
        id: (u16, u16),
        bits: &[(u64, u16)],
        abs: &[Abs],
        effects: u32,
    ) -> std::io::Result<Device> {
        let f =
            OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open("/dev/uinput")?;
        let d = Device(f);
        for (request, bit) in bits {
            d.ioctl(*request, *bit as libc::c_ulong)?;
        }
        for (code, min, max) in abs {
            d.ioctl_ptr(
                UI_ABS_SETUP,
                &mut AbsSetup {
                    code: *code,
                    value: 0,
                    min: *min,
                    max: *max,
                    fuzz: 0,
                    flat: 0,
                    resolution: 0,
                },
            )?;
        }
        let mut s = Setup {
            bus: 3,
            vendor: id.0,
            product: id.1,
            version: 0x110,
            name: [0; 80],
            ff_effects_max: effects,
        };
        s.name[..name.len()].copy_from_slice(name.as_bytes());
        d.ioctl_ptr(UI_DEV_SETUP, &mut s)?;
        d.ioctl(UI_DEV_CREATE, 0)?;
        Ok(d)
    }

    fn ioctl(&self, request: u64, arg: libc::c_ulong) -> std::io::Result<()> {
        let r = unsafe { libc::ioctl(self.0.as_raw_fd(), request as _, arg) };
        if r < 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn ioctl_ptr<T>(&self, request: u64, arg: &mut T) -> std::io::Result<()> {
        self.ioctl(request, arg as *mut T as libc::c_ulong)
    }

    /// Sends events as one report.
    fn send(&mut self, events: &[(u16, u16, i32)]) {
        let mut buf = vec![];
        for (kind, code, value) in events.iter().chain([&(EV_SYN, 0, 0)]) {
            buf.extend([0u8; std::mem::size_of::<libc::timeval>()]);
            buf.extend(kind.to_ne_bytes());
            buf.extend(code.to_ne_bytes());
            buf.extend(value.to_ne_bytes());
        }
        let _ = self.0.write_all(&buf);
    }

    /// The next event coming back from games: rumble.
    fn next(&mut self) -> Option<(u16, u16, i32)> {
        const T: usize = std::mem::size_of::<libc::timeval>();
        let mut b = [0u8; T + 8];
        (self.0.read(&mut b).ok()? == b.len()).then(|| {
            let u = |i: usize| u16::from_ne_bytes([b[T + i], b[T + i + 1]]);
            (u(0), u(2), i32::from_ne_bytes(b[T + 4..].try_into().unwrap()))
        })
    }
}

fn mouse_code(m: MouseButton) -> u16 {
    match m {
        MouseButton::Left => 0x110,
        MouseButton::Right => 0x111,
        MouseButton::Middle => 0x112,
        MouseButton::Back => 0x113,
        MouseButton::Forward => 0x114,
    }
}

const PAD_BUTTONS: [(PadButton, u16); 12] = [
    (PadButton::A, 0x130),
    (PadButton::B, 0x131),
    (PadButton::X, 0x133),
    (PadButton::Y, 0x134),
    (PadButton::LB, 0x136),
    (PadButton::RB, 0x137),
    (PadButton::View, 0x13A),
    (PadButton::Menu, 0x13B),
    (PadButton::Guide, 0x13C),
    (PadButton::LS, 0x13D),
    (PadButton::RS, 0x13E),
    (PadButton::Share, 0xA7),
];
/// X Y Z RX RY RZ HAT0X HAT0Y, as the kernel's xpad driver has them.
const PAD_AXES: [Abs; 8] = [
    (0, -32768, 32767),
    (1, -32768, 32767),
    (2, 0, 255),
    (3, -32768, 32767),
    (4, -32768, 32767),
    (5, 0, 255),
    (0x10, -1, 1),
    (0x11, -1, 1),
];

/// The pad's whole state as events.
fn pad_events(s: &PadState) -> Vec<(u16, u16, i32)> {
    let stick = |v: f64| (v.clamp(-1.0, 1.0) * 32767.0).round() as i32;
    let trigger = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as i32;
    let hat = |minus, plus| s.has(plus) as i32 - s.has(minus) as i32;
    let axes = [
        stick(s.sticks[0]),
        stick(s.sticks[1]),
        trigger(s.triggers[0]),
        stick(s.sticks[2]),
        stick(s.sticks[3]),
        trigger(s.triggers[1]),
        hat(PadButton::DLeft, PadButton::DRight),
        hat(PadButton::DUp, PadButton::DDown),
    ];
    let buttons = PAD_BUTTONS.iter().map(|(b, code)| (EV_KEY, *code, s.has(*b) as i32));
    buttons.chain(PAD_AXES.iter().zip(axes).map(|(a, v)| (EV_ABS, a.0, v))).collect()
}

struct Pad {
    device: Device,
    last: Option<PadState>,
    /// What games uploaded: strong, weak, ms.
    effects: [(u16, u16, u16); 16],
}

impl Pad {
    fn create() -> std::io::Result<Pad> {
        let mut bits = vec![
            (UI_SET_EVBIT, EV_KEY),
            (UI_SET_EVBIT, EV_ABS),
            (UI_SET_EVBIT, EV_FF),
            (UI_SET_FFBIT, FF_RUMBLE),
        ];
        bits.extend(PAD_BUTTONS.iter().map(|(_, code)| (UI_SET_KEYBIT, *code)));
        Ok(Pad {
            device: Device::create("Microsoft X-Box 360 pad", OWN_PAD, &bits, &PAD_AXES, 16)?,
            last: None,
            effects: Default::default(),
        })
    }

    /// Answers the games' uploads and returns the last rumble they played.
    fn rumble(&mut self) -> Option<(u16, u16, u32)> {
        let mut out = None;
        while let Some((kind, code, value)) = self.device.next() {
            match (kind, code) {
                (EV_UINPUT, 1) => {
                    let mut u = FfUpload { request: value as u32, ..Default::default() };
                    if self.device.ioctl_ptr(UI_BEGIN_FF_UPLOAD, &mut u).is_ok() {
                        if let Some(e) = self.effects.get_mut(u.effect.id as usize) {
                            *e = (u.effect.strong, u.effect.weak, u.effect.length);
                        }
                        u.result = 0;
                        let _ = self.device.ioctl_ptr(UI_END_FF_UPLOAD, &mut u);
                    }
                }
                (EV_UINPUT, 2) => {
                    let mut e = [value as u32, 0, 0];
                    if self.device.ioctl_ptr(UI_BEGIN_FF_ERASE, &mut e).is_ok() {
                        e[1] = 0;
                        let _ = self.device.ioctl_ptr(UI_END_FF_ERASE, &mut e);
                    }
                }
                (EV_FF, id) if (id as usize) < self.effects.len() => {
                    let (strong, weak, ms) = self.effects[id as usize];
                    // No length means until it is stopped.
                    let ms = if ms == 0 { 5000 } else { ms as u32 };
                    out = Some(if value > 0 { (strong, weak, ms) } else { (0, 0, 0) });
                }
                _ => {}
            }
        }
        out
    }
}

// ── X11 ─────────────────────────────────────────────────────────────────

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;

struct X11 {
    c: RustConnection,
    root: Window,
    active: u32,
    pid: u32,
    has_res: bool,
}

/// The display, over its socket on this computer. x11rb's own connect could
/// also look up a host and reach it over the network, so it isn't used, and
/// that code isn't in the program at all.
fn open_display() -> Option<(RustConnection, usize)> {
    use x11rb::reexports::x11rb_protocol::{
        parse_display::{parse_display, ConnectAddress},
        xauth::get_auth,
    };
    use x11rb::rust_connection::DefaultStream;
    let display = parse_display(None).ok()?;
    let screen = display.screen.into();
    let stream = display.connect_instruction().find_map(|a| match a {
        ConnectAddress::Socket(path) => std::os::unix::net::UnixStream::connect(path).ok(),
        _ => None,
    })?;
    let (stream, (family, address)) = DefaultStream::from_unix_stream(stream).ok()?;
    let (name, data) = get_auth(family, &address, display.display).ok().flatten().unwrap_or_default();
    let c = RustConnection::connect_to_stream_with_auth_info(stream, screen, name, data).ok()?;
    Some((c, screen))
}

impl X11 {
    fn connect() -> Option<X11> {
        let (c, screen) = open_display()?;
        let root = c.setup().roots[screen].root;
        let atom = |n: &[u8]| Some(c.intern_atom(false, n).ok()?.reply().ok()?.atom);
        let (active, pid) = (atom(b"_NET_ACTIVE_WINDOW")?, atom(b"_NET_WM_PID")?);
        // The server knows the real process; _NET_WM_PID is what the app says
        // of itself, which is wrong inside a container.
        let has_res = c.extension_information(x11rb::protocol::res::X11_EXTENSION_NAME).ok()?.is_some()
            && c.res_query_version(1, 2)
                .ok()?
                .reply()
                .is_ok_and(|v| v.server_major > 1 || v.server_minor >= 2);
        Some(X11 { c, root, active, pid, has_res })
    }

    fn number(&self, w: Window, atom: u32) -> Option<u32> {
        let r = self.c.get_property(false, w, atom, AtomEnum::ANY, 0, 1).ok()?.reply().ok()?;
        let v = r.value32()?.next()?;
        (v != 0).then_some(v)
    }

    fn active_window(&self) -> Option<Window> {
        self.number(self.root, self.active)
    }

    fn owner(&self, w: Window) -> Option<u32> {
        let ask = || {
            let spec = ClientIdSpec { client: w, mask: ClientIdMask::LOCAL_CLIENT_PID };
            let r = self.c.res_query_client_ids(&[spec]).ok()?.reply().ok()?;
            r.ids.iter().find_map(|i| i.value.first().copied()).filter(|p| *p != 0)
        };
        self.has_res.then(ask).flatten().or_else(|| self.number(w, self.pid))
    }

    /// A window's place on the screen, and the screen's size.
    fn geometry(&self, w: Window) -> Option<([f64; 4], (f64, f64))> {
        let g = self.c.get_geometry(w).ok()?.reply().ok()?;
        let at = self.c.translate_coordinates(w, self.root, 0, 0).ok()?.reply().ok()?;
        let s = self.c.get_geometry(self.root).ok()?.reply().ok()?;
        Some((
            [at.dst_x, at.dst_y]
                .map(f64::from)
                .into_iter()
                .chain([g.width, g.height].map(f64::from))
                .collect::<Vec<_>>()
                .try_into()
                .ok()?,
            (s.width.into(), s.height.into()),
        ))
    }
}

/// What a process is, from the parts of /proc anyone may read. The kernel
/// doesn't let a sealed process see another's `exe` link, but it does let it
/// read the command line. Steam starts each game through helpers that name it
/// in full ("reaper SteamLaunch AppId=620 -- /.../common/Portal 2/hl2.sh"), so
/// the parents are read too.
fn app_of(pid: u32) -> Option<AppInfo> {
    let args = |pid: u32| -> Vec<String> {
        let b = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        b.split(|c| *c == 0)
            .filter(|a| !a.is_empty())
            .map(|a| String::from_utf8_lossy(a).into_owned())
            .collect()
    };
    let parent = |pid: u32| -> Option<u32> {
        // "pid (name) state ppid": the name may hold anything, so from the last ")".
        let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        s.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok().filter(|p| *p > 1)
    };
    let own = args(pid);
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|s| s.trim().to_string());
    let mut app = describe_command(&own, name);
    let mut up = parent(pid);
    for _ in 0..12 {
        let Some(p) = up.filter(|_| app.steam_folder().is_none()) else {
            break;
        };
        if let Some(game) = args(p)
            .iter()
            .skip_while(|a| !a.starts_with("SteamLaunch"))
            .find(|a| a.contains("/steamapps/common/") && !is_tool(a))
        {
            app.executable_path = Some(game.clone());
        }
        up = parent(p);
    }
    (app != AppInfo::default()).then_some(app)
}

/// Proton and the runtimes live among the games.
fn is_tool(path: &str) -> bool {
    path.split("/steamapps/common/")
        .nth(1)
        .is_some_and(|p| p.starts_with("Proton") || p.starts_with("SteamLinuxRuntime"))
}

fn describe_command(args: &[String], name: Option<String>) -> AppInfo {
    let mut app = AppInfo { name, ..Default::default() };
    let Some(first) = args.first() else {
        return app;
    };
    let b = first.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        app.windows_path = Some(first.clone());
        app.name = first.rsplit(['\\', '/']).next().map(String::from);
    } else if !is_tool(first) {
        app.executable_path = Some(first.clone());
    }
    app
}

// ── The backend ─────────────────────────────────────────────────────────

const UINPUT_NEED: &str = "padkit can't open /dev/uinput, which it makes its keyboard, mouse and pad with: install the padkit package or run install-linux.sh, then log in again";

pub fn diagnostics() -> Vec<String> {
    match OpenOptions::new().write(true).open("/dev/uinput") {
        Ok(_) => vec![],
        Err(_) => vec![UINPUT_NEED.into()],
    }
}

pub struct Linux {
    live: bool,
    keyboard: Option<Device>,
    mouse: Option<Device>,
    /// An absolute pointer, for click-to-move.
    tablet: Option<Device>,
    pad: Option<Pad>,
    pad_error: Option<String>,
    x11: Option<X11>,
    held: BTreeSet<Act>,
    /// The parts of a pixel, a wheel step and a notch still to send.
    rest: (f64, f64),
    wheel_rest: (f64, f64),
    notch: (i32, i32),
}

impl Linux {
    pub fn new(live: bool) -> Linux {
        let mut l = Linux {
            live,
            keyboard: None,
            mouse: None,
            tablet: None,
            pad: None,
            pad_error: None,
            x11: X11::connect(),
            held: BTreeSet::new(),
            rest: (0.0, 0.0),
            wheel_rest: (0.0, 0.0),
            notch: (0, 0),
        };
        if l.x11.is_none() {
            crate::log("no X11 display: every app gets the default profile");
        }
        if live {
            if let Err(e) = l.make_devices() {
                crate::log(&format!("/dev/uinput: {e}"));
            }
        }
        l
    }

    fn make_devices(&mut self) -> std::io::Result<()> {
        let own = |n| (0x1209, n); // pid.codes, for things without a vendor
        let keys = Key::all().filter_map(Key::linux).map(|k| (UI_SET_KEYBIT, k));
        let keys: Vec<_> = [(UI_SET_EVBIT, EV_KEY)].into_iter().chain(keys).collect();
        self.keyboard = Some(Device::create("padkit keyboard", own(1), &keys, &[], 0)?);
        let buttons: Vec<_> = MouseButton::ALL.iter().map(|m| (UI_SET_KEYBIT, mouse_code(*m))).collect();
        let mut mouse = vec![(UI_SET_EVBIT, EV_KEY), (UI_SET_EVBIT, EV_REL)];
        mouse.extend(&buttons);
        mouse.extend(REL.map(|r| (UI_SET_RELBIT, r)));
        self.mouse = Some(Device::create("padkit mouse", own(2), &mouse, &[], 0)?);
        let mut tablet = vec![(UI_SET_EVBIT, EV_KEY), (UI_SET_EVBIT, EV_ABS)];
        tablet.extend(&buttons);
        self.tablet =
            Some(Device::create("padkit pointer", own(3), &tablet, &[(0, 0, 65535), (1, 0, 65535)], 0)?);
        Ok(())
    }

    fn press(&mut self, a: Act, down: bool) {
        let (device, code) = match a {
            Act::Key(k) => (&mut self.keyboard, k.linux()),
            Act::Mouse(m) => (&mut self.mouse, Some(mouse_code(m))),
            _ => return,
        };
        let (Some(d), Some(code)) = (device, code) else {
            return;
        };
        d.send(&[(EV_KEY, code, down as i32)]);
        if down {
            self.held.insert(a);
        } else {
            self.held.remove(&a);
        }
    }

    fn place(&mut self, cx: f64, cy: f64, dx: f64, dy: f64) {
        let at = || {
            let x = self.x11.as_ref()?;
            let ([left, top, w, h], screen) = x.geometry(x.active_window()?)?;
            Some((window_point([left, top, w, h], cx, cy, dx, dy), screen))
        };
        let Some(((x, y), (sw, sh))) = at() else {
            return;
        };
        let scale =
            |v: f64, size: f64| (v / (size - 1.0).max(1.0) * 65535.0).round().clamp(0.0, 65535.0) as i32;
        if let Some(t) = self.tablet.as_mut() {
            t.send(&[(EV_ABS, 0, scale(x, sw)), (EV_ABS, 1, scale(y, sh))]);
        }
    }
}

/// A point of a window, held inside it.
fn window_point([left, top, w, h]: [f64; 4], cx: f64, cy: f64, dx: f64, dy: f64) -> (f64, f64) {
    let x = (left + cx * w + dx * h).round().clamp(left, left + (w - 1.0).max(0.0));
    let y = (top + cy * h + dy * h).round().clamp(top, top + (h - 1.0).max(0.0));
    (x, y)
}

impl Backend for Linux {
    fn platform(&self) -> Platform {
        Platform::Linux
    }

    fn perform(&mut self, outs: &[Output]) {
        for o in outs {
            match o {
                Output::Down(a) => self.press(*a, true),
                Output::Up(a) => self.press(*a, false),
                Output::System(s) => {
                    let keys = s.keys(Platform::Linux).into_iter().flatten();
                    let keys: Vec<u16> =
                        keys.filter_map(|k| Key::parse(k, Platform::Linux)?.linux()).collect();
                    if let Some(d) = self.keyboard.as_mut() {
                        keys.iter().for_each(|k| d.send(&[(EV_KEY, *k, 1)]));
                        keys.iter().rev().for_each(|k| d.send(&[(EV_KEY, *k, 0)]));
                    }
                }
                Output::Move(dx, dy) => {
                    let (x, y) = (dx + self.rest.0, dy + self.rest.1);
                    self.rest = (x.fract(), y.fract());
                    let moved = [(EV_REL, 0, x as i32), (EV_REL, 1, y as i32)];
                    let moved: Vec<_> = moved.into_iter().filter(|m| m.2 != 0).collect();
                    if let Some(m) = self.mouse.as_mut().filter(|_| !moved.is_empty()) {
                        m.send(&moved);
                    }
                }
                Output::Scroll(dx, dy) => {
                    // Positive dy scrolls up (wheel forward); positive dx left.
                    let h = -dx * WHEEL_PER_PIXEL + self.wheel_rest.0;
                    let v = dy * WHEEL_PER_PIXEL + self.wheel_rest.1;
                    self.wheel_rest = (h.fract(), v.fract());
                    let mut events = vec![];
                    for (code, notch_code, step, notch) in
                        [(12, 6, h as i32, &mut self.notch.0), (11, 8, v as i32, &mut self.notch.1)]
                    {
                        if step != 0 {
                            events.push((EV_REL, code, step));
                            *notch += step;
                            // Programs that only know whole notches.
                            if *notch / 120 != 0 {
                                events.push((EV_REL, notch_code, *notch / 120));
                                *notch %= 120;
                            }
                        }
                    }
                    if let Some(m) = self.mouse.as_mut().filter(|_| !events.is_empty()) {
                        m.send(&events);
                    }
                }
                Output::Notch(n) => {
                    if let Some(m) = self.mouse.as_mut() {
                        m.send(&[(EV_REL, 11, n * 120), (EV_REL, 8, *n)]);
                    }
                }
                Output::Place { cx, cy, dx, dy } => self.place(*cx, *cy, *dx, *dy),
            }
        }
    }

    fn release_everything(&mut self) {
        let (modifiers, plain): (Vec<Act>, Vec<Act>) = self.held.iter().partition(|a| a.is_modifier());
        for a in plain.into_iter().chain(modifiers) {
            self.press(a, false);
        }
    }

    fn front_app(&mut self) -> Option<AppInfo> {
        let x = self.x11.as_ref()?;
        app_of(x.owner(x.active_window()?)?)
    }

    fn set_pad_enabled(&mut self, on: bool) {
        if !on {
            self.pad = None;
        } else if self.pad.is_none() && self.live {
            match Pad::create() {
                Ok(p) => (self.pad, self.pad_error) = (Some(p), None),
                Err(e) => self.pad_error = Some(e.to_string()),
            }
        }
    }

    fn pad(&mut self, state: &PadState) {
        let Some(p) = self.pad.as_mut().filter(|p| p.last != Some(*state)) else {
            return;
        };
        p.device.send(&pad_events(state));
        p.last = Some(*state);
    }

    fn rumble(&mut self) -> Option<(u16, u16, u32)> {
        self.pad.as_mut()?.rumble()
    }

    fn own_pad(&self) -> Option<(u16, u16)> {
        Some(OWN_PAD)
    }

    fn needs(&self) -> Vec<String> {
        if self.live && self.keyboard.is_none() {
            vec![UINPUT_NEED.into()]
        } else {
            vec![]
        }
    }

    fn status(&self) -> Vec<String> {
        vec![
            match (&self.pad, &self.pad_error) {
                (Some(_), _) => "virtual pad: Xbox 360 controller (uinput)".into(),
                (None, Some(e)) => format!("virtual pad: unavailable: {e}"),
                (None, None) => "virtual pad: off".into(),
            },
            match &self.x11 {
                Some(_) => "apps: seen through X11; native Wayland windows get the default profile".into(),
                None => "apps: no X11 display, so every app gets the default profile".into(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn names_a_program_by_its_command() {
        let proton = describe_command(
            &args(&[r"Z:\home\me\.steam\steamapps\common\Path of Exile 2\PathOfExileSteam.exe"]),
            None,
        );
        assert_eq!(proton.portable_name().as_deref(), Some("steam:Path of Exile 2"));
        assert!(proton.is_game());
        let native = describe_command(&args(&["/usr/lib/firefox/firefox"]), Some("firefox".into()));
        assert_eq!(
            (native.portable_name().as_deref(), native.is_game()),
            (Some("/usr/lib/firefox/firefox"), false)
        );
        assert!(is_tool("/home/me/.steam/steamapps/common/Proton 9.0/proton"));
        assert!(!is_tool("/home/me/.steam/steamapps/common/Portal 2/hl2.sh"));
    }

    #[test]
    fn reads_this_process() {
        let me = app_of(std::process::id()).unwrap();
        assert!(me.executable_path.unwrap().contains("padkit"), "argv[0] is the test program");
    }

    #[test]
    fn a_point_stays_in_its_window() {
        assert_eq!(window_point([100.0, 50.0, 800.0, 600.0], 0.5, 0.5, 0.0, 0.0), (500.0, 350.0));
        assert_eq!(window_point([100.0, 50.0, 800.0, 600.0], 0.5, 0.5, 9.0, -9.0), (899.0, 50.0));
    }

    /// One of the system's input devices, opened the way a game opens it.
    fn open(name: &str) -> Device {
        let dirs = std::fs::read_dir("/sys/class/input").unwrap().flatten();
        let is = |d: &std::fs::DirEntry| {
            std::fs::read_to_string(d.path().join("device/name")).is_ok_and(|n| n.trim() == name)
        };
        let dir = dirs
            .filter(|d| d.file_name().to_string_lossy().starts_with("event"))
            .find(is)
            .unwrap_or_else(|| panic!("no {name}"));
        let path = std::path::Path::new("/dev/input").join(dir.file_name());
        Device(
            OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        )
    }

    fn read(d: &mut Device) -> Vec<(u16, u16, i32)> {
        std::thread::sleep(std::time::Duration::from_millis(100));
        std::iter::from_fn(|| d.next()).filter(|e| e.0 != EV_SYN && e.0 != 4).collect()
    }

    /// CI starts the sealed agent with tests/e2e.json, then this: it plugs in
    /// a controller, as hardware would, and reads the keyboard that answers.
    #[test]
    #[ignore = "needs a running agent; scripts/test-linux-agent.sh runs it"]
    fn a_controller_works_the_running_agent() {
        let bits: Vec<_> = [(UI_SET_EVBIT, EV_KEY), (UI_SET_EVBIT, EV_ABS)]
            .into_iter()
            .chain(PAD_BUTTONS.iter().map(|(_, c)| (UI_SET_KEYBIT, *c)))
            .collect();
        // A real Xbox 360 pad's id, which the agent must not take for its own.
        let mut hardware = Device::create("Wired test pad", (0x045E, 0x028E), &bits, &PAD_AXES, 0).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let status = crate::control::ask("status").unwrap();
        assert!(status.contains("045e:028e"), "{status}");
        let (mut keyboard, mut mouse, mut pad) =
            (open("padkit keyboard"), open("padkit mouse"), open("Microsoft X-Box 360 pad"));
        hardware.send(&[(EV_KEY, 0x130, 1)]);
        assert_eq!(read(&mut keyboard), [(EV_KEY, 29, 1), (EV_KEY, 46, 1)], "A is Ctrl+C");
        hardware.send(&[(EV_KEY, 0x130, 0)]);
        assert_eq!(read(&mut keyboard).len(), 2);
        hardware.send(&[(EV_KEY, 0x131, 1)]);
        assert_eq!(read(&mut pad), [(EV_KEY, 0x131, 1)], "B is the virtual pad's B");
        hardware.send(&[(EV_KEY, 0x131, 0), (EV_ABS, 0, 32767)]);
        let moves = read(&mut mouse);
        assert!(
            moves.len() > 5 && moves.iter().all(|m| m.0 == EV_REL && m.1 == 0 && m.2 > 0),
            "the stick moves the pointer: {moves:?}"
        );
        drop(hardware);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let _ = read(&mut mouse);
        assert!(read(&mut mouse).is_empty(), "unplugging it stops the pointer");
    }

    /// Stands in for a window manager that says this program's window is in
    /// front. CI runs it under Xvfb.
    #[test]
    fn x11_names_the_app_in_front() {
        use x11rb::protocol::xproto::{PropMode, WindowClass};
        use x11rb::wrapper::ConnectionExt as _;
        let Some(x) = X11::connect() else {
            assert!(std::env::var_os("PADKIT_TEST_X11").is_none(), "CI gives this test a display");
            return;
        };
        let w = x.c.generate_id().unwrap();
        x.c.create_window(
            0,
            w,
            x.root,
            10,
            20,
            300,
            200,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &Default::default(),
        )
        .unwrap();
        x.c.change_property32(PropMode::REPLACE, x.root, x.active, AtomEnum::WINDOW, &[w]).unwrap();
        x.c.sync().unwrap();
        let seen = X11::connect().unwrap();
        assert_eq!(seen.active_window(), Some(w));
        assert!(seen.has_res);
        assert_eq!(seen.owner(w), Some(std::process::id()));
        assert_eq!(seen.geometry(w).unwrap().0, [10.0, 20.0, 300.0, 200.0]);
        x.c.change_property32(PropMode::REPLACE, x.root, x.active, AtomEnum::WINDOW, &[0]).unwrap();
        x.c.sync().unwrap();
        assert_eq!(seen.active_window(), None, "a native Wayland window is in front");
    }

    /// Makes the real devices and reads them back as a game would. Skipped
    /// where /dev/uinput can't be opened; CI opens it up and asks for it.
    #[test]
    fn the_devices_are_real() {
        if !diagnostics().is_empty() {
            assert!(std::env::var_os("PADKIT_TEST_UINPUT").is_none(), "CI gives this test /dev/uinput");
            println!("no /dev/uinput; skipped");
            return;
        }
        let mut l = Linux::new(true);
        l.set_pad_enabled(true);
        assert!(l.needs().is_empty() && l.pad.is_some(), "{:?}", l.pad_error);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let (mut keyboard, mut mouse, mut pad) =
            (open("padkit keyboard"), open("padkit mouse"), open("Microsoft X-Box 360 pad"));
        let a = padkit_core::action::parse_chord("Ctrl+C", Platform::Linux).unwrap();
        l.perform(&[Output::Down(a[0]), Output::Down(a[1])]);
        assert_eq!(read(&mut keyboard), [(EV_KEY, 29, 1), (EV_KEY, 46, 1)]);
        l.release_everything();
        assert_eq!(read(&mut keyboard), [(EV_KEY, 46, 0), (EV_KEY, 29, 0)], "modifiers go last");
        l.perform(&[Output::Move(3.4, -2.0), Output::Move(0.7, 0.0), Output::Scroll(0.0, 53.0)]);
        assert_eq!(
            read(&mut mouse),
            [(EV_REL, 0, 3), (EV_REL, 1, -2), (EV_REL, 0, 1), (EV_REL, 11, 120), (EV_REL, 8, 1)]
        );
        let mut s = PadState::default();
        s.press(PadButton::A);
        s.press(PadButton::DUp);
        s.triggers[1] = 1.0;
        l.pad(&s);
        assert_eq!(read(&mut pad), [(EV_KEY, 0x130, 1), (EV_ABS, 5, 255), (EV_ABS, 0x11, -1)]);

        // A game uploads a rumble and plays it. The upload waits for an
        // answer, so it runs beside the backend.
        let game = std::thread::spawn(move || {
            const EVIOCSFF: u64 = 1 << 30 | 48 << 16 | (b'E' as u64) << 8 | 0x80;
            let mut e = FfEffect {
                kind: FF_RUMBLE,
                id: -1,
                strong: 0x8000,
                weak: 0x4000,
                length: 200,
                ..Default::default()
            };
            pad.ioctl_ptr(EVIOCSFF, &mut e).unwrap();
            pad.send(&[(EV_FF, e.id as u16, 1)]);
            pad
        });
        let heard = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            l.rumble()
        });
        assert_eq!(heard, Some((0x8000, 0x4000, 200)));
        game.join().unwrap();
    }
}
