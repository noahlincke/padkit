//! The window: SDL makes it and draws egui's triangles in it. No browser
//! engine, and nothing here that could load a page.

use egui::epaint::{ImageDelta, Primitive};
use egui::{
    pos2, vec2, Color32, Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, TextureId, Vec2,
};
use sdl3_sys::everything::*;
use std::collections::HashMap;
use std::ffi::{c_int, CStr, CString};
use std::ptr;
use std::time::{Duration, Instant};

pub const SIZE: (i32, i32) = (1200, 780);
const MIN_SIZE: (i32, i32) = (980, 640);

fn sdl_error(what: &str) -> String {
    format!("{what}: {}", unsafe { CStr::from_ptr(SDL_GetError()) }.to_string_lossy())
}

/// Draws egui's output with an SDL renderer, whatever that draws on.
struct Painter {
    renderer: *mut SDL_Renderer,
    textures: HashMap<TextureId, *mut SDL_Texture>,
    vertices: Vec<SDL_Vertex>,
}

impl Painter {
    fn set(&mut self, id: TextureId, delta: &ImageDelta) {
        let egui::ImageData::Color(image) = &delta.image;
        let [w, h] = image.resolution().map(|n| n as c_int);
        unsafe {
            if delta.pos.is_none() {
                if let Some(old) = self.textures.remove(&id) {
                    SDL_DestroyTexture(old);
                }
                let t =
                    SDL_CreateTexture(self.renderer, SDL_PIXELFORMAT_RGBA32, SDL_TEXTUREACCESS_STATIC, w, h);
                SDL_SetTextureBlendMode(t, SDL_BLENDMODE_BLEND_PREMULTIPLIED);
                SDL_SetTextureScaleMode(t, SDL_SCALEMODE_LINEAR);
                self.textures.insert(id, t);
            }
            let Some(t) = self.textures.get(&id) else {
                return;
            };
            let [x, y] = delta.pos.unwrap_or_default().map(|n| n as c_int);
            SDL_UpdateTexture(*t, &SDL_Rect { x, y, w, h }, image.pixels().as_ptr().cast(), w * 4);
        }
    }

    fn paint(&mut self, ctx: &Context, mut out: egui::FullOutput, background: Color32) {
        for (id, deltas) in &out.textures_delta.set {
            deltas.iter().for_each(|d| self.set(*id, d));
        }
        let scale = out.pixels_per_point;
        unsafe {
            SDL_SetRenderClipRect(self.renderer, ptr::null());
            SDL_SetRenderDrawColor(self.renderer, background.r(), background.g(), background.b(), 255);
            SDL_RenderClear(self.renderer);
            for p in ctx.tessellate(out.shapes, scale) {
                let Primitive::Mesh(mesh) = &p.primitive else {
                    continue;
                };
                let texture = self.textures.get(&mesh.texture_id).copied().unwrap_or(ptr::null_mut());
                let c = p.clip_rect;
                let (x, y) = ((c.min.x * scale).round() as c_int, (c.min.y * scale).round() as c_int);
                let clip = SDL_Rect {
                    x,
                    y,
                    w: (c.max.x * scale).round() as c_int - x,
                    h: (c.max.y * scale).round() as c_int - y,
                };
                if clip.w <= 0 || clip.h <= 0 {
                    continue;
                }
                SDL_SetRenderClipRect(self.renderer, &clip);
                self.vertices.clear();
                self.vertices.extend(mesh.vertices.iter().map(|v| {
                    let [r, g, b, a] = v.color.to_array().map(|c| c as f32 / 255.0);
                    SDL_Vertex {
                        position: SDL_FPoint { x: v.pos.x * scale, y: v.pos.y * scale },
                        color: SDL_FColor { r, g, b, a },
                        tex_coord: SDL_FPoint { x: v.uv.x, y: v.uv.y },
                    }
                }));
                let (v, i) = (&self.vertices, &mesh.indices);
                SDL_RenderGeometry(
                    self.renderer,
                    texture,
                    v.as_ptr(),
                    v.len() as c_int,
                    i.as_ptr().cast(),
                    i.len() as c_int,
                );
            }
        }
        for id in &out.textures_delta.free {
            if let Some(t) = self.textures.remove(id) {
                unsafe { SDL_DestroyTexture(t) };
            }
        }
        out.textures_delta.clear();
    }
}

/// Wakes the window from another thread, when there is something new to show.
pub fn wake() {
    unsafe {
        let mut e: SDL_Event = std::mem::zeroed();
        e.r#type = SDL_EVENT_USER.0;
        SDL_PushEvent(&mut e);
    }
}

/// Opens the window and runs `frame` until it is closed. `seal` is called
/// once the window is up.
pub fn run(
    ctx: &Context,
    background: Color32,
    seal: impl FnOnce() -> Result<(), String>,
    mut frame: impl FnMut(&mut egui::Ui),
) -> Result<(), String> {
    unsafe {
        SDL_SetAppMetadata(c"padkit".as_ptr(), c"".as_ptr(), c"padkit".as_ptr());
        SDL_SetHint(SDL_HINT_VIDEO_ALLOW_SCREENSAVER, c"1".as_ptr());
        SDL_SetHint(SDL_HINT_MOUSE_FOCUS_CLICKTHROUGH, c"1".as_ptr());
        if !SDL_Init(SDL_INIT_VIDEO) {
            return Err(sdl_error("no display"));
        }
        let flags = SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY | SDL_WINDOW_HIDDEN;
        let window = SDL_CreateWindow(c"padkit".as_ptr(), SIZE.0, SIZE.1, flags);
        if window.is_null() {
            return Err(sdl_error("window"));
        }
        // Where a window's size is in pixels, it has to grow with the display.
        let grow = SDL_GetWindowDisplayScale(window) / SDL_GetWindowPixelDensity(window);
        let sized = |(w, h): (i32, i32)| ((w as f32 * grow) as c_int, (h as f32 * grow) as c_int);
        if grow > 1.01 {
            let (w, h) = sized(SIZE);
            SDL_SetWindowSize(window, w, h);
            SDL_SetWindowPosition(window, SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED);
        }
        let (w, h) = sized(MIN_SIZE);
        SDL_SetWindowMinimumSize(window, w, h);
        let renderer = SDL_CreateRenderer(window, ptr::null());
        if renderer.is_null() {
            return Err(sdl_error("renderer"));
        }
        SDL_SetRenderVSync(renderer, 1);
        // The Mac takes the icon from the app's bundle.
        if !cfg!(target_os = "macos") {
            let png = include_bytes!("../../../../packaging/icons/window.png");
            let icon = SDL_LoadPNG_IO(SDL_IOFromConstMem(png.as_ptr().cast(), png.len()), true);
            SDL_SetWindowIcon(window, icon);
            SDL_DestroySurface(icon);
        }
        crate::platform::window::dress(window);
        let mut painter = Painter { renderer, textures: HashMap::new(), vertices: vec![] };
        let mut input = Input { window, modifiers: Modifiers::default(), pointer: Pos2::ZERO };
        let start = Instant::now();
        let mut raw = RawInput { focused: true, max_texture_side: Some(8192), ..Default::default() };
        let mut seal = Some(seal);
        let mut cursors: HashMap<i32, *mut SDL_Cursor> = HashMap::new();
        let mut typing = false;
        // The first frames settle the layout before anyone sees them.
        let mut wait = Duration::ZERO;
        let mut drawn = 0;
        loop {
            let mut e: SDL_Event = std::mem::zeroed();
            let mut more = SDL_WaitEventTimeout(&mut e, wait.as_millis().min(60_000) as c_int);
            while more {
                if matches!(SDL_EventType(e.r#type), SDL_EVENT_QUIT | SDL_EVENT_WINDOW_CLOSE_REQUESTED) {
                    SDL_Quit();
                    return Ok(());
                }
                input.read(&e, &mut raw);
                more = SDL_PollEvent(&mut e);
            }
            let scale = SDL_GetWindowDisplayScale(window).max(0.5);
            let (mut w, mut h) = (0, 0);
            SDL_GetWindowSizeInPixels(window, &mut w, &mut h);
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32) / scale));
            raw.time = Some(start.elapsed().as_secs_f64());
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
            let out = ctx.run_ui(raw.take(), &mut frame);
            raw.focused = input.focused();

            let wants_text = out.platform_output.ime.is_some();
            if wants_text != typing {
                typing = wants_text;
                if typing {
                    SDL_StartTextInput(window)
                } else {
                    SDL_StopTextInput(window)
                };
            }
            let icon = system_cursor(out.platform_output.cursor_icon);
            SDL_SetCursor(*cursors.entry(icon.0).or_insert_with(|| SDL_CreateSystemCursor(icon)));
            let delay =
                out.viewport_output.get(&egui::ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
            painter.paint(ctx, out, background);
            SDL_RenderPresent(renderer);
            drawn += 1;
            wait = if drawn < 3 { Duration::ZERO } else { delay.min(Duration::from_secs(60)) };
            if drawn == 2 {
                SDL_ShowWindow(window);
                SDL_RaiseWindow(window);
            }
            // By now the graphics driver has loaded and compiled what it needs.
            if drawn == 4 {
                if let Some(seal) = seal.take() {
                    seal()?;
                }
            }
        }
    }
}

fn system_cursor(c: egui::CursorIcon) -> SDL_SystemCursor {
    match c {
        egui::CursorIcon::PointingHand => SDL_SYSTEM_CURSOR_POINTER,
        egui::CursorIcon::Text => SDL_SYSTEM_CURSOR_TEXT,
        egui::CursorIcon::ResizeHorizontal | egui::CursorIcon::ResizeColumn => SDL_SYSTEM_CURSOR_EW_RESIZE,
        egui::CursorIcon::Grab | egui::CursorIcon::Grabbing => SDL_SYSTEM_CURSOR_MOVE,
        _ => SDL_SYSTEM_CURSOR_DEFAULT,
    }
}

struct Input {
    window: *mut SDL_Window,
    modifiers: Modifiers,
    pointer: Pos2,
}

impl Input {
    fn focused(&self) -> bool {
        unsafe { SDL_GetWindowFlags(self.window) & SDL_WINDOW_INPUT_FOCUS != 0 }
    }

    fn point(&self, x: f32, y: f32) -> Pos2 {
        let k = unsafe { SDL_GetWindowPixelDensity(self.window) / SDL_GetWindowDisplayScale(self.window) };
        pos2(x * k, y * k)
    }

    fn read(&mut self, e: &SDL_Event, raw: &mut RawInput) {
        let modifiers = self.modifiers;
        unsafe {
            match SDL_EventType(e.r#type) {
                SDL_EVENT_MOUSE_MOTION => {
                    self.pointer = self.point(e.motion.x, e.motion.y);
                    raw.events.push(Event::PointerMoved(self.pointer));
                }
                t @ (SDL_EVENT_MOUSE_BUTTON_DOWN | SDL_EVENT_MOUSE_BUTTON_UP) => {
                    self.pointer = self.point(e.button.x, e.button.y);
                    let button = match e.button.button as i32 {
                        1 => PointerButton::Primary,
                        2 => PointerButton::Middle,
                        3 => PointerButton::Secondary,
                        _ => return,
                    };
                    raw.events.push(Event::PointerButton {
                        pos: self.pointer,
                        button,
                        pressed: t == SDL_EVENT_MOUSE_BUTTON_DOWN,
                        modifiers,
                    });
                }
                SDL_EVENT_MOUSE_WHEEL => raw.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: Vec2::new(-e.wheel.x, e.wheel.y),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers,
                }),
                SDL_EVENT_WINDOW_MOUSE_LEAVE => raw.events.push(Event::PointerGone),
                SDL_EVENT_WINDOW_FOCUS_GAINED => raw.events.push(Event::WindowFocused(true)),
                SDL_EVENT_WINDOW_FOCUS_LOST => raw.events.push(Event::WindowFocused(false)),
                SDL_EVENT_TEXT_INPUT if !e.text.text.is_null() => {
                    let typed = CStr::from_ptr(e.text.text).to_string_lossy();
                    raw.events.push(Event::Text(typed.into_owned()));
                }
                t @ (SDL_EVENT_KEY_DOWN | SDL_EVENT_KEY_UP) => {
                    let pressed = t == SDL_EVENT_KEY_DOWN;
                    let held = |m: SDL_Keymod| e.key.r#mod & m != SDL_KMOD_NONE;
                    let mac = cfg!(target_os = "macos");
                    self.modifiers = Modifiers {
                        alt: held(SDL_KMOD_ALT),
                        ctrl: held(SDL_KMOD_CTRL),
                        shift: held(SDL_KMOD_SHIFT),
                        mac_cmd: mac && held(SDL_KMOD_GUI),
                        command: held(if mac { SDL_KMOD_GUI } else { SDL_KMOD_CTRL }),
                    };
                    let name =
                        CStr::from_ptr(SDL_GetScancodeName(e.key.scancode)).to_string_lossy().into_owned();
                    if pressed && !e.key.repeat {
                        super::record(&name, e.key.r#mod);
                    }
                    if let Some(key) = egui_key(&name) {
                        raw.modifiers_event(self.modifiers);
                        raw.events.push(Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: e.key.repeat,
                            modifiers: self.modifiers,
                        });
                    }
                }
                _ => {}
            }
        }
    }
}

trait ModifiersEvent {
    fn modifiers_event(&mut self, m: Modifiers);
}
impl ModifiersEvent for RawInput {
    fn modifiers_event(&mut self, m: Modifiers) {
        self.events.push(Event::ModifiersChanged(m));
    }
}

/// SDL's names are egui's, but for these.
fn egui_key(name: &str) -> Option<Key> {
    Key::from_name(match name {
        "Return" | "Keypad Enter" => "Enter",
        n => n,
    })
}

/// The same frames drawn into a picture, with no window to see: the app's own
/// screenshots.
pub fn picture(
    ctx: &Context,
    background: Color32,
    size: Vec2,
    scale: f32,
    file: &std::path::Path,
    mut frame: impl FnMut(&mut egui::Ui),
) -> Result<(), String> {
    unsafe {
        SDL_SetHint(SDL_HINT_MAC_BACKGROUND_APP, c"1".as_ptr());
        if !SDL_Init(SDL_INIT_VIDEO) {
            return Err(sdl_error("no display"));
        }
        let (w, h) = ((size.x * scale) as c_int, (size.y * scale) as c_int);
        let window = SDL_CreateWindow(c"padkit".as_ptr(), 64, 64, SDL_WINDOW_HIDDEN);
        let renderer = SDL_CreateRenderer(window, ptr::null());
        let canvas = SDL_CreateTexture(renderer, SDL_PIXELFORMAT_RGBA32, SDL_TEXTUREACCESS_TARGET, w, h);
        if canvas.is_null() {
            return Err(sdl_error("renderer"));
        }
        SDL_SetRenderTarget(renderer, canvas);
        let mut painter = Painter { renderer, textures: HashMap::new(), vertices: vec![] };
        for i in 0..20 {
            let mut raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(i as f64 * 0.1),
                focused: true,
                ..Default::default()
            };
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
            let out = ctx.run_ui(raw, &mut frame);
            painter.paint(ctx, out, background);
        }
        SDL_SetRenderClipRect(renderer, ptr::null());
        let pixels = SDL_RenderReadPixels(renderer, ptr::null());
        let path = CString::new(file.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let ok = !pixels.is_null() && SDL_SavePNG(pixels, path.as_ptr());
        if ok {
            Ok(())
        } else {
            Err(sdl_error("picture"))
        }
    }
}
