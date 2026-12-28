//! Where the mouse was while playing, saved on this computer for the replay: only read from
//! Windows about 60 times a second, and only while the game's own window is in front. No hook, no
//! look into the game, nothing sent to it or shown in it. Off until the user turns it on.
//!
//! - `watch`: what is worth saving, second by second (no Windows, no files, no clock of its own);
//! - `format`: the file, in blocks that are each whole or left out;
//! - `clock`, `track`: read back, "where was the mouse at this game time";
//! - `files`: one file per match, also after a crash or a reconnect;
//! - `service`: the switch, the game, and the thread that does the looking.

// Nothing in the app reads a recording yet: the 3D replay will.
#[cfg_attr(not(test), allow(dead_code))]
pub mod clock;
pub mod files;
pub mod format;
pub mod service;
#[cfg_attr(not(test), allow(dead_code))]
pub mod track;
pub mod watch;

#[cfg(test)]
mod tests;
