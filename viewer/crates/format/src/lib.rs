//! The replay viewer's file (`.ovr`): what is in it (`types`), how it is written and read (`file`), and how number rows are kept small (`track`).
//! See ../../README.md. No file access and no clock, so it runs the same in a browser.
mod file;
mod track;
mod types;
pub use file::{with_helpers, write, Error, Reader, Section, MAGIC, VERSION};
pub use track::{Marks, Places, Steps};
pub use types::*;
