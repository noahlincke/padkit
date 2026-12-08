//! padkit's core: everything that is the same on the Mac and on Windows.
//! The layout file, the layer engine, the trackpads, the ring and profile
//! matching. No OS calls live here, so all of it is tested on any machine.

pub mod engine;
pub mod layout;
pub mod matcher;
pub mod names;
pub mod tracker;
pub mod xbox;

pub use engine::{Engine, InputFrame, Output, Slot};
pub use layout::{Layout, LayoutError, Profile};
pub use matcher::{profile_for, AppInfo};
pub use names::Platform;
pub use tracker::Touch;
pub use xbox::PadState;
