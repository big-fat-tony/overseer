//! What a pack may have of the game: for the dodge trainer the sounds of the skill shots, for the replay those of attacks and casts, for both the cursor.
//! They are the game's files, so they are part of a private pack, made there, and never of this repository. Without them both are silent and have
//! the usual cursor.
pub mod bank;
pub mod cursor;
pub mod ears;
pub mod sounds;

/// Where they are in a pack. (A name there has small letters, digits, `_` and `-`.)
pub const CURSOR: &str = "trainer/cursor.ova";
/// That over an enemy.
pub const ENEMY: &str = "trainer/cursor-enemy.ova";
pub const FLASH: &str = "trainer/flash.ova";
/// What a last hit of one's own sounds like, one cast.
pub const GOLD: &str = "trainer/gold.ova";
/// The names of all the others, one a line. So nothing is asked for that isn't there, and of a pack without them only this.
pub const LIST: &str = "trainer/list.ova";
/// The sounds of a skill shot.
pub fn sounds_file(champion: &str, spell: &str, missile: &str) -> String {
    format!("trainer/{champion}-{spell}-{missile}.ova").to_lowercase()
}
/// The names in a [`LIST`].
pub fn listed(b: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(b).lines().filter(|l| l.starts_with("trainer/") && l.ends_with(".ova")).map(String::from).collect()
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_list_has_only_names_of_files() {
        let zap = sounds_file("Zap", "ZapQ", "ZapQMissile");
        assert_eq!(zap, "trainer/zap-zapq-zapqmissile.ova");
        assert_eq!(listed(format!("{CURSOR}\n{zap}\n\n<html>\n").as_bytes()), [CURSOR, &zap]);
        assert!(listed(&[]).is_empty() && listed(&[0xff; 9]).is_empty());
    }
}
