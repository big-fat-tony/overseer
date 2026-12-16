//! Embeds chapters into a finished recording by remuxing it with ffmpeg (no re-encode).
//! ffmpeg writes both QuickTime and Nero chapters, so mpv, VLC and MPC-HC all show them.

use anyhow::{anyhow, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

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

/// Write `ffmetadata` chapters into `video` in place. On failure the original video is left
/// untouched and the chapters are kept beside it as `<name>.chapters.txt` (FFMETADATA), so they
/// can be applied later with
/// `ffmpeg -i video.mp4 -i video.chapters.txt -map 0 -map_chapters 1 -c copy out.mp4`.
pub fn embed_chapters(video: &Path, ffmetadata: &str) -> Result<()> {
    let meta = sibling(video, ".chapters.txt");
    fs::write(&meta, ffmetadata).with_context(|| format!("writing {}", meta.display()))?;
    let tmp = sibling(video, ".chapters.tmp.mp4");

    // the muxer may still be closing the file right after the recording stops
    let mut last_err = anyhow!("ffmpeg did not run");
    for attempt in 0..5 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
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
            Ok(o) if o.status.success() => {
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
