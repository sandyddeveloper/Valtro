//! One dock window (one per monitor): a glass dock in the middle of its
//! side, drawn from a `BarScene`, and hit-tested for clicks. As a notch it
//! hangs flush from the edge with curved shoulders at both ends (the window
//! includes them; the buttons sit in the body between); as an island it is
//! a rounded pill floating off the edge.
//!
//! The dock is only as long as its contents. When that length changes it
//! springs to the new one the way the island does: growing moves the window
//! first and grows the glass from where it was; shrinking shrinks the glass
//! inside the window, which follows once the animation ends
//! (`finish_shrink`).

mod draw;
mod draw_items;
mod layout_paint;
mod snow;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_visual;
mod types;
mod visibility;
mod window;

#[cfg(test)]
pub(in crate::taskbar) use draw::{hit_at, hits_of};
pub use snow::DockSnow;
pub use types::{BarHit, BarScene, ICON, Mic, Net, Sound, TRAY_ICON, TaskCell, centred};
pub use window::Bar;
