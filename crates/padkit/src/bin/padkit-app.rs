//! The app without a console window behind it, for the Start menu. Everywhere
//! else `padkit` itself opens the app.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    padkit_lib::app_main();
}
