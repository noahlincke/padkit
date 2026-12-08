//! macOS backend: to be ported from padmac's Output.swift (CGEvent keys,
//! mouse, scroll, media keys, Mac.* actions), System.swift (frontmost app,
//! Wine argv[0]), VirtualPad.swift (IOHIDUserDevice Xbox Wireless
//! Controller using padkit_core::xbox) and the permission prompts.

use super::Backend;
use padkit_core::{AppInfo, Output, PadState, Platform};

pub struct Mac {
    _live: bool,
}

impl Mac {
    pub fn new(live: bool) -> Mac {
        Mac { _live: live }
    }
}

impl Backend for Mac {
    fn platform(&self) -> Platform {
        Platform::Mac
    }
    fn perform(&mut self, _outs: &[Output]) {
        todo!("port padmac Output.swift")
    }
    fn release_everything(&mut self) {}
    fn front_app(&mut self) -> Option<AppInfo> {
        None
    }
    fn set_pad_enabled(&mut self, _on: bool) {}
    fn pad(&mut self, _state: &PadState) {}
    fn rumble(&mut self) -> Option<(u16, u16, u32)> {
        None
    }
    fn status(&self) -> Vec<String> {
        vec!["macOS backend: not ported yet".into()]
    }
}
