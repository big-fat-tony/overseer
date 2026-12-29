//! What the game has for the dodge trainer: the sounds of the skill shots and the cursor. They are the game's files, so they are part of a private pack
//! (see `examples/export.rs`) and never of this repository. Without them the trainer is silent.
//!
//! [`sounds`] and [`cursor`] are what the page gets. With the feature `read`: [`files`] makes them from the game's files, where [`bank`] finds what an
//! event plays, and [`wave`] decodes the audio.
#[cfg(feature = "read")]
pub mod bank;
pub mod cursor;
#[cfg(feature = "read")]
pub mod files;
pub mod sounds;
#[cfg(feature = "read")]
pub mod wave;

/// Where they are in a pack. (A name there has small letters, digits, `_` and `-`.)
pub const CURSOR: &str = "trainer/cursor.ova";
pub const FLASH: &str = "trainer/flash.ova";
/// The sounds of a skill shot.
pub fn sounds_file(champion: &str, spell: &str, missile: &str) -> String {
    format!("trainer/{champion}-{spell}-{missile}.ova").to_lowercase()
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
