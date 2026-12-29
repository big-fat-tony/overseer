//! Is there room for so many bytes on the drive of this path? For whatever writes large files.

use std::path::{Path, PathBuf};

use sysinfo::Disks;

/// How many bytes are free on the drive of this path, which need not exist yet. None: not known,
/// as for a folder on another computer.
pub fn free(at: &Path) -> Option<u64> {
    drive(&Disks::new_with_refreshed_list(), at).map(|d| d.1)
}

/// The same, and whether the other path is on that drive too (not known counts as yes).
pub fn free_beside(at: &Path, other: &Path) -> Option<(u64, bool)> {
    let disks = Disks::new_with_refreshed_list();
    let (begins, free) = drive(&disks, at)?;
    let same = drive(&disks, other).is_none_or(|o| o.0 == begins);
    Some((free, same))
}

/// Where the drive of this path begins, and what is free there.
fn drive(disks: &Disks, at: &Path) -> Option<(PathBuf, u64)> {
    let at = std::path::absolute(at).ok()?;
    let there = at.ancestors().find(|p| p.exists())?;
    let on = disks.iter().filter(|d| there.starts_with(d.mount_point()));
    on.max_by_key(|d| d.mount_point().components().count())
        .map(|d| (d.mount_point().to_path_buf(), d.available_space()))
}

/// None: `need` bytes fit there, or nobody knows. Else why not, for the player:
/// "3.1 GB are free on its drive, and 8.0 GB are needed".
#[allow(dead_code)] // (the upload asks it)
pub fn lacks(at: &Path, need: u64) -> Option<String> {
    free(at).filter(|f| *f < need).map(|f| line(f, need))
}

/// What must be free to write a second copy of a file of this size, with something left for
/// everything else on the drive.
pub fn for_copy(size: u64) -> u64 {
    size + size / 20 + 1_000_000_000
}

/// The same words for numbers that are known already.
pub fn line(free: u64, need: u64) -> String {
    let gb = |b: u64| b as f64 / 1e9;
    format!(
        "{:.1} GB are free on its drive, and {:.1} GB are needed",
        gb(free),
        gb(need)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_how_much_is_free_and_how_much_is_needed() {
        // (of a folder that isn't there yet: the drive it will be on)
        let at = std::env::temp_dir().join("overseer-not-there/yet");
        assert!(free(&at).is_some());
        assert!(free_beside(&at, &std::env::temp_dir()).unwrap().1);
        assert_eq!(lacks(&at, 0), None);
        let why = lacks(&at, u64::MAX).unwrap();
        assert!(why.contains("GB are free on its drive"), "{why}");
        assert_eq!(
            line(3_100_000_000, 8_000_000_000),
            "3.1 GB are free on its drive, and 8.0 GB are needed"
        );
    }
}
