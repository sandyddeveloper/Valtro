//! Task manager: a light sampler (only runs while the panel is open) and the
//! panel. Windows' own Task Manager is untouched.

pub mod calc;
#[cfg(test)]
mod calc_tests;
pub mod endtask;
mod metrics;
pub mod panel;
#[cfg(test)]
mod panel_tests;
mod render;
pub mod sampler;
pub(crate) mod sys;
