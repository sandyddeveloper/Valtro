//! Windows notifications mirrored into the island and Option B floating glass toast stack.

mod actions;
pub mod banner_takeover;
pub mod history;
pub mod listener;
pub mod panel;
#[cfg(test)]
mod panel_tests;
mod render;
pub mod store;
pub mod swipe;
mod toast_draw;
pub mod toast_host;
pub mod toast_images;
mod toast_wnd;
pub mod toast_xml;
pub mod windows_settings;
