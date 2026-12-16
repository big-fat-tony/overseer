//! For recordings made before the recorder wrote game summaries: read the length and chapters
//! from the MP4 with ffprobe, or from the `.chapters.txt` the recorder leaves when ffmpeg failed.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

use crate::application::features::recorder::game_info::ChapterMark;

fn ffprobe() -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new("ffprobe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Video length in seconds and its chapters, when ffprobe is on PATH.
pub fn probe(video: &Path) -> Option<(f64, Vec<ChapterMark>)> {
    let out = ffprobe()
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_chapters",
        ])
        .arg(video)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_ffprobe(&String::from_utf8_lossy(&out.stdout))
}

pub fn parse_ffprobe(json: &str) -> Option<(f64, Vec<ChapterMark>)> {
    let v: Value = serde_json::from_str(json).ok()?;
    let num = |x: Option<&Value>| {
        x.and_then(Value::as_str)
            .and_then(|s| s.parse::<f64>().ok())
    };
    let duration = num(v.pointer("/format/duration")).unwrap_or(0.0);
    let chapters = v
        .get("chapters")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|c| {
                    Some(ChapterMark {
                        start: num(c.get("start_time"))?,
                        title: c
                            .pointer("/tags/title")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some((duration, chapters))
}

/// Chapters from an FFMETADATA file (`START`/`title` in milliseconds, `\` escapes).
pub fn parse_ffmetadata(text: &str) -> Vec<ChapterMark> {
    let mut out = Vec::new();
    let mut start: Option<f64> = None;
    for line in text.lines() {
        if line == "[CHAPTER]" {
            start = None;
        } else if let Some(ms) = line.strip_prefix("START=") {
            start = ms.parse::<f64>().ok().map(|m| m / 1000.0);
        } else if let Some(t) = line.strip_prefix("title=") {
            if let Some(s) = start.take() {
                let mut title = String::new();
                let mut esc = false;
                for c in t.chars() {
                    if esc || c != '\\' {
                        title.push(c);
                        esc = false;
                    } else {
                        esc = true;
                    }
                }
                out.push(ChapterMark { start: s, title });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ffprobe_json() {
        let json = r#"{"chapters":[{"id":0,"start_time":"0.000000","tags":{"title":"Start"}},
            {"id":1,"start_time":"65.000000","tags":{"title":"Minions spawn"}}],
            "format":{"duration":"1872.400000"}}"#;
        let (d, ch) = parse_ffprobe(json).unwrap();
        assert_eq!(d, 1872.4);
        assert_eq!(
            ch[1],
            ChapterMark {
                start: 65.0,
                title: "Minions spawn".into()
            }
        );
    }

    #[test]
    fn reads_ffmetadata() {
        let text = ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=5500\ntitle=Start\n\
            [CHAPTER]\nTIMEBASE=1/1000\nSTART=5500\nEND=20000\ntitle=Kill: Zed\\; \\=\\#\n";
        let ch = parse_ffmetadata(text);
        assert_eq!(
            ch[1],
            ChapterMark {
                start: 5.5,
                title: "Kill: Zed; =#".into()
            }
        );
    }
}
