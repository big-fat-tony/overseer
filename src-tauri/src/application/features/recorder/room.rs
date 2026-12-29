//! Is there room on the drive for the next recording? A video that ends because the drive is full
//! may not play at all, so this is said before the game.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::config::RecorderConfig;
use crate::adapters::outbound::drive_room;

/// How many of the newest recordings say how large the next one can be.
const RECENT: usize = 20;
/// How many seconds a long game takes, for a guess when there is no recording yet.
const LONG: f64 = 45. * 60.;

/// How many bytes the next recording may get: as the largest of the recent ones, else a guess from
/// the settings.
pub fn next_recording(cfg: &RecorderConfig) -> u64 {
    largest(&cfg.folder).unwrap_or_else(|| guess(cfg))
}

fn largest(folder: &Path) -> Option<u64> {
    let mut all: Vec<(SystemTime, u64)> = (std::fs::read_dir(folder).ok()?.flatten())
        .filter(|f| {
            let name = f.file_name().to_string_lossy().to_lowercase();
            name.ends_with(".mp4") && !name.ends_with(".tmp.mp4")
        })
        .filter_map(|f| f.metadata().ok())
        .filter(|m| m.is_file() && m.len() > 0)
        .filter_map(|m| Some((m.modified().ok()?, m.len())))
        .collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    all.iter().take(RECENT).map(|f| f.1).max()
}

/// 12 Mbit/s for 1080p, 30 pictures a second and medium quality, more or less with the settings.
/// (Nobody measured this: it only counts until there is a recording.)
fn guess(cfg: &RecorderConfig) -> u64 {
    let height: f64 = match cfg.resolution.as_str() {
        "720p" => 720.,
        "1080p" => 1080.,
        _ => 1440.,
    };
    let quality = 2f64.powf((25. - f64::from(cfg.cqp())) / 6.);
    let bits = 12e6 * (height / 1080.).powi(2) * f64::from(cfg.fps) / 30. * quality;
    (bits / 8. * LONG) as u64
}

/// What everything else that writes large files leaves free on the drive of the recordings: three
/// times the largest recent one, for the video, its copy with chapters and one more game.
#[derive(Clone, Debug, PartialEq)]
pub struct Spare {
    pub recordings: PathBuf,
    pub bytes: u64,
}
/// At least so much.
const LEAST: u64 = 10_000_000_000;

pub fn spare(cfg: &RecorderConfig) -> Spare {
    Spare {
        recordings: cfg.folder.clone(),
        bytes: (next_recording(cfg) * 3).max(LEAST),
    }
}

impl Spare {
    /// None: `need` bytes fit on the drive of `at` and leave enough. Else why not, for the player.
    pub fn lacks(&self, at: &Path, need: u64) -> Option<String> {
        let (free, same) = drive_room::free_beside(at, &self.recordings)?;
        self.says(free, same, need)
    }

    fn says(&self, free: u64, same_drive: bool, need: u64) -> Option<String> {
        let need = need.saturating_add(if same_drive { self.bytes } else { OTHERS });
        (free < need).then(|| {
            let why = drive_room::line(free, need);
            format!("{TOO_FULL}: {why} so that your next recordings fit too")
        })
    }
}
/// How much stays free on other drives.
const OTHERS: u64 = 2_000_000_000;
/// With these words begins every such line. The decoder's own updater says them too.
pub const TOO_FULL: &str = "There is too little room on the drive";

/// A line for the player when the next recording, and the second copy that is written to put the
/// chapters in, don't fit.
pub fn warning(cfg: &RecorderConfig) -> Option<String> {
    says(drive_room::free(&cfg.folder)?, next_recording(cfg))
}

fn says(free: u64, recording: u64) -> Option<String> {
    let need = drive_room::for_copy(recording) + recording;
    let what = match free {
        f if f < recording => "may stop in the middle and be lost",
        f if f < need => "may be saved without chapters",
        _ => return None,
    };
    let line = drive_room::line(free, need);
    Some(format!(
        "Your next recording {what}: {line}. Make room before you play."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_warns_when_the_recording_or_its_second_copy_does_not_fit() {
        const GB: u64 = 1_000_000_000;
        assert_eq!(says(10 * GB, 4 * GB), None);
        let no_chapters = says(9 * GB, 4 * GB).unwrap();
        assert!(no_chapters.contains("without chapters"), "{no_chapters}");
        let lost = says(3 * GB, 4 * GB).unwrap();
        assert!(lost.contains("stop in the middle"), "{lost}");
        assert!(lost.contains("3.0 GB are free") && lost.contains("9.2 GB are needed"));
    }

    #[test]
    fn others_leave_room_for_the_next_recordings() {
        let at = std::env::temp_dir();
        let spare_of = |bytes| Spare {
            recordings: at.clone(),
            bytes,
        };
        assert!(spare_of(u64::MAX).lacks(&at, 1).is_some());
        let of = spare_of(12);
        assert_eq!(of.says(15, true, 3), None);
        assert_eq!(of.says(OTHERS + 3, false, 3), None);
        assert!(of.says(OTHERS + 2, false, 3).is_some());
        let why = of.says(14, true, 3).unwrap();
        assert!(why.starts_with(TOO_FULL), "{why}");
        // three times what the settings say, and never less than 10 GB
        let folder = at.join("overseer-no-recordings");
        let cfg = |quality: &str| RecorderConfig {
            folder: folder.clone(),
            quality: quality.into(),
            ..Default::default()
        };
        assert_eq!(spare(&cfg("low")).bytes, LEAST);
        assert_eq!(spare(&cfg("max")).bytes, next_recording(&cfg("max")) * 3);
    }

    #[test]
    fn the_largest_recording_says_how_much_or_else_the_settings() {
        let folder = std::env::temp_dir().join(format!("overseer-room-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let cfg = |quality: &str| RecorderConfig {
            folder: folder.clone(),
            quality: quality.into(),
            ..Default::default()
        };
        let medium = next_recording(&cfg("medium"));
        assert!((3_000_000_000..5_000_000_000).contains(&medium), "{medium}");
        assert!(next_recording(&cfg("max")) > medium);
        for (name, size) in [
            ("a.mp4", 10),
            ("b.MP4", 30),
            ("c.chapters.tmp.mp4", 90),
            ("d.rofl", 90),
        ] {
            std::fs::write(folder.join(name), vec![0; size]).unwrap();
        }
        assert_eq!(next_recording(&cfg("medium")), 30);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
