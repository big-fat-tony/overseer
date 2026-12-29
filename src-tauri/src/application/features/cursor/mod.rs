//! Where the mouse was while playing, saved on this computer for the replay: only read from
//! Windows about 60 times a second, with the few keys that move the camera, and only while the game's own window is in front. No hook, no
//! look into the game, nothing sent to it or shown in it. Off until the user turns it on.
//!
//! - `watch`: what is worth saving, second by second (no Windows, no files, no clock of its own);
//! - `files`: one file per match, also after a crash or a reconnect;
//! - `keys`: the keys that move the camera, and no others;
//! - `settings`: once at the start, where the game's own settings put the minimap and the HUD;
//! - `service`: the switch, the game, and the thread that does the looking.
//!
//! The file itself, and "where was the mouse at this game time", are in `viewer/crates/mouse`: the
//! 3D replay reads it there.

pub mod files;
pub mod keys;
pub mod service;
pub mod settings;
pub mod watch;

pub use ovr_mouse::format;

#[cfg(test)]
mod tests;
