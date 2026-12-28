//! The replay viewer's file (`.ovr`): what is in it (`types`), how it is written and read (`file`), and how number rows are kept small (`track`).
//! See ../../README.md. No file access and no clock, so it runs the same in a browser.
mod aims;
mod bounce;
mod fight;
mod file;
mod plan;
mod purse;
mod ranks;
mod spoken;
mod told;
mod track;
mod types;
pub use aims::*;
pub use bounce::*;
pub use fight::*;
pub use file::{packed, stored, unpacked, with, with_aims, with_bounces, with_fights, with_followed, with_helpers, with_purses, with_ranges, with_ranks, with_rest, with_soldiers, with_spoken, with_told, write, Error, Reader, Section, MAGIC, VERSION};
pub use plan::{afterwards, set_right};
pub use purse::*;
pub use ranks::*;
pub use spoken::*;
pub use told::*;
pub use track::{Marks, Places, Steps};
pub use types::*;
