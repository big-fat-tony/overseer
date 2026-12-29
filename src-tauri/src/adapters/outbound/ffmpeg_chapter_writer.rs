//! Embeds chapters into a finished recording by remuxing it with ffmpeg (no re-encode).
//! ffmpeg writes both QuickTime and Nero chapters, so mpv, VLC and MPC-HC all show them.

use anyhow::{anyhow, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::drive_room;

fn ffmpeg_command() -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new("ffmpeg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn sibling(video: &Path, suffix: &str) -> PathBuf {
    let stem = video
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("recording");
    video.with_file_name(format!("{stem}{suffix}"))
}

/// The copy has the same pictures and sound, so it is about as large. One that was cut off isn't.
fn whole(size: u64, copy: &Path) -> bool {
    fs::metadata(copy).is_ok_and(|m| m.len() >= size / 10 * 9)
}

/// Write `ffmetadata` chapters into `video` in place. On failure the original video is left
/// untouched and the chapters are kept beside it as `<name>.chapters.txt` (FFMETADATA), so they
/// can be applied later with
/// `ffmpeg -i video.mp4 -i video.chapters.txt -map 0 -map_chapters 1 -c copy out.mp4`.
///
/// ffmpeg writes a second whole copy, which takes the place of the first one only when it is
/// complete. When it doesn't fit on the drive it is not begun. `free`: the bytes left there.
pub fn embed_chapters(
    video: &Path,
    ffmetadata: &str,
    free: impl Fn(&Path) -> Option<u64>,
) -> Result<()> {
    let meta = sibling(video, ".chapters.txt");
    fs::write(&meta, ffmetadata).with_context(|| format!("writing {}", meta.display()))?;
    let tmp = sibling(video, ".chapters.tmp.mp4");

    // the muxer may still be closing the file right after the recording stops
    let mut last_err = anyhow!("ffmpeg did not run");
    for attempt in 0..5 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let size = fs::metadata(video).map_or(0, |m| m.len());
        let need = drive_room::for_copy(size);
        if let Some(free) = free(video).filter(|f| *f < need) {
            last_err = anyhow!(
                "no room for the copy with chapters: {}",
                drive_room::line(free, need)
            );
            break;
        }
        let out = ffmpeg_command()
            .args(["-v", "error", "-y", "-i"])
            .arg(video)
            .arg("-i")
            .arg(&meta)
            .args([
                "-map",
                "0",
                "-map_metadata",
                "1",
                "-map_chapters",
                "1",
                "-c",
                "copy",
            ])
            .args(["-movflags", "+faststart"])
            .arg(&tmp)
            .output();
        match out {
            Ok(o) if o.status.success() && whole(size, &tmp) => {
                fs::rename(&tmp, video)
                    .with_context(|| format!("replacing {}", video.display()))?;
                let _ = fs::remove_file(&meta);
                return Ok(());
            }
            Ok(o) => {
                last_err = anyhow!(
                    "ffmpeg failed: {}",
                    String::from_utf8_lossy(&o.stderr).trim()
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(anyhow!(
                    "ffmpeg is not on PATH; chapters kept in {}",
                    meta.display()
                ));
            }
            Err(e) => last_err = e.into(),
        }
        let _ = fs::remove_file(&tmp);
    }
    Err(last_err.context(format!("chapters kept in {}", meta.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_room_for_the_copy_the_video_stays_whole_with_its_chapters_beside_it() {
        let folder = std::env::temp_dir().join(format!("overseer-chapters-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let video = folder.join("a game.mp4");
        fs::write(&video, "whole").unwrap();
        let why = embed_chapters(&video, "chapters", |_| Some(1_000_000_000)).unwrap_err();
        assert!(format!("{why:#}").contains("no room"), "{why:#}");
        assert_eq!(fs::read_to_string(&video).unwrap(), "whole");
        let beside = folder.join("a game.chapters.txt");
        assert_eq!(fs::read_to_string(beside).unwrap(), "chapters");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2, "and no copy");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_copy_that_was_cut_off_does_not_count_as_whole() {
        let copy = std::env::temp_dir().join(format!("overseer-copy-{}", std::process::id()));
        fs::write(&copy, vec![0; 95]).unwrap();
        assert!(whole(100, &copy) && !whole(200, &copy));
        fs::remove_file(&copy).unwrap();
        assert!(!whole(100, &copy));
    }
}
