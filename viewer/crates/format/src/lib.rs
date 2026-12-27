//! The replay viewer's file (`.ovr`): what is in it (`types`), how it is written and read (`file`), and how number rows are kept small (`track`).
//! See ../../README.md. No file access and no clock, so it runs the same in a browser.
mod bounce;
mod fight;
mod file;
mod track;
mod types;
pub use bounce::*;
pub use fight::*;
pub use file::{with_bounces, with_fights, with_followed, with_helpers, with_ranges, with_soldiers, write, Error, Reader, Section, MAGIC, VERSION};
pub use track::{Marks, Places, Steps};
pub use types::*;
