//! padkit's core: everything that is the same on every system. The layout
//! file, the layer engine, the trackpads, the game library and profile
//! matching. No OS calls live here, so all of it is tested on any machine.

pub mod action;
mod apply;
pub mod control;
pub mod edit;
pub mod engine;
pub mod layout;
pub mod library;
pub mod matcher;
pub mod tracker;
pub mod xbox;

pub use action::{Act, Platform};
pub use control::{Control, Controls};
pub use engine::{Engine, InputFrame, Output};
pub use layout::{Layout, LayoutError, Profile};
pub use matcher::{profile_for, AppInfo};
pub use tracker::Touch;
pub use xbox::PadState;
