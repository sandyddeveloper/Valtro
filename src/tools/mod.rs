//! The Tools tab: screenshots, and files into other formats.

pub mod capture;
#[cfg(test)]
mod capture_tests;
pub mod choose;
pub mod convert;
pub mod documents;
pub mod libre;
pub mod media;
pub mod office;
pub mod pages;
pub mod panel;
pub mod pdf;
pub mod picker;
#[cfg(test)]
mod picker_tests;
pub mod transfers;

use capture::{Saved, Thumb};

#[derive(Debug)]
pub enum News {
    DragIn,
    Files(Vec<String>),
    Shots(Vec<Thumb>),
    Shot(Result<Saved, String>),
    Progress { job: u64, part: f32 },
    Converted { job: u64, outcome: convert::Outcome },
}
