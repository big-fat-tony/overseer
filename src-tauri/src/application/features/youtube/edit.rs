//! The edited copy of a recording that gets uploaded: the loading screen cut off and overlay
//! panels drawn on, re-encoding only the few seconds the panels cover.
//!
//! A video can be cut without re-encoding only at a keyframe. The recordings have one every
//! ~8 s, plus one where the loading screen gives way to the game (the encoder adds one on the
//! scene change), so the cut costs nothing. The stretches under a panel are re-encoded from
//! the keyframe before to the keyframe after and spliced between untouched copies; the audio
//! is copied whole, cut at the same frame.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::application::features::recorder::game_info::EditMark;

/// The MP4 tag an edited video carries, so it is never edited again whatever else is lost.
pub const TAG: &str = "overseer_edit";

/// The tag's value: "v1 cut=79.200 game_start=79.000" (`game_start=none` when not known).
pub fn tag_value(m: &EditMark) -> String {
    let gs = m
        .game_start
        .map(|g| format!("{g:.3}"))
        .unwrap_or_else(|| "none".into());
    format!("v1 cut={:.3} game_start={gs}", m.cut)
}

/// The mark in a tag's value; any value at all means the video was edited, so one that can't
/// be read still gives a mark (with nothing cut).
pub fn parse_tag(v: &str) -> EditMark {
    let mut m = EditMark {
        cut: 0.0,
        game_start: None,
    };
    for part in v.split_whitespace() {
        if let Some(c) = part.strip_prefix("cut=") {
            m.cut = c.parse().unwrap_or(0.0);
        } else if let Some(g) = part.strip_prefix("game_start=") {
            m.game_start = g.parse().ok();
        }
    }
    m
}

fn tool(name: &str) -> Command {
    let mut cmd = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// As [`run`], but ended at once when `stop` is set.
fn run_until(mut cmd: Command, what: &str, stop: &AtomicBool) -> Result<String> {
    let out = output_until(&mut cmd, stop);
    if stop.load(Ordering::SeqCst) {
        bail!("{what}: stopped");
    }
    text_of(out, what)
}

fn output_until(cmd: &mut Command, stop: &AtomicBool) -> std::io::Result<Output> {
    let pipes = cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = pipes.stdin(Stdio::null()).spawn()?;
    // both pipes are read all the time, or a full one would hold the program up
    fn read(pipe: Option<impl Read>) -> Vec<u8> {
        let mut v = Vec::new();
        let _ = pipe.map(|mut p| p.read_to_end(&mut v));
        v
    }
    let (out, err) = (child.stdout.take(), child.stderr.take());
    std::thread::scope(|s| {
        let (stdout, stderr) = (s.spawn(|| read(out)), s.spawn(|| read(err)));
        let status = loop {
            if stop.load(Ordering::SeqCst) {
                let _ = child.kill();
                break child.wait()?;
            }
            match child.try_wait()? {
                Some(status) => break status,
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        Ok(Output {
            status,
            stdout: stdout.join().unwrap_or_default(),
            stderr: stderr.join().unwrap_or_default(),
        })
    })
}

fn run(mut cmd: Command, what: &str) -> Result<String> {
    text_of(cmd.output(), what)
}

fn text_of(out: std::io::Result<Output>, what: &str) -> Result<String> {
    let out = out
        .map_err(|e| anyhow!("{what}: could not start ({e}); is ffmpeg installed and on PATH?"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = err.lines().rev().take(4).collect();
        bail!(
            "{what} failed: {}",
            tail.into_iter().rev().collect::<Vec<_>>().join(" / ")
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What the re-encoded pieces must match.
#[derive(Debug, Clone)]
pub struct VideoInfo {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    /// "30/1"
    pub fps: String,
    pub pix_fmt: String,
    pub bit_rate: u64,
    pub duration: f64,
    /// The file is already an edited video (see [`TAG`]).
    pub edited: Option<EditMark>,
}

pub fn probe(src: &Path) -> Result<VideoInfo> {
    let mut cmd = tool("ffprobe");
    cmd.args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .arg(
            "stream=codec_name,width,height,r_frame_rate,pix_fmt,bit_rate:format=duration,bit_rate:format_tags=overseer_edit",
        )
        .args(["-of", "json"])
        .arg(src);
    let v: Value = serde_json::from_str(&run(cmd, "ffprobe")?)?;
    let s = &v["streams"][0];
    let num = |x: &Value| {
        x.as_str()
            .and_then(|t| t.parse::<f64>().ok())
            .or_else(|| x.as_f64())
    };
    Ok(VideoInfo {
        codec: s["codec_name"].as_str().unwrap_or("").to_string(),
        width: s["width"].as_u64().unwrap_or(0) as u32,
        height: s["height"].as_u64().unwrap_or(0) as u32,
        fps: s["r_frame_rate"].as_str().unwrap_or("30/1").to_string(),
        pix_fmt: s["pix_fmt"].as_str().unwrap_or("yuv420p").to_string(),
        bit_rate: num(&s["bit_rate"])
            .or_else(|| num(&v["format"]["bit_rate"]))
            .unwrap_or(12e6) as u64,
        duration: num(&v["format"]["duration"]).unwrap_or(0.0),
        edited: v["format"]["tags"][TAG].as_str().map(parse_tag),
    })
}

/// Times of all keyframes, in seconds.
pub fn keyframes(src: &Path, stop: &AtomicBool) -> Result<Vec<f64>> {
    let mut cmd = tool("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-skip_frame",
        "nokey",
        "-show_entries",
        "frame=pts_time",
        "-of",
        "csv=p=0",
    ])
    .arg(src);
    let mut kf: Vec<f64> = run_until(cmd, "listing keyframes", stop)?
        .lines()
        .filter_map(|l| l.trim().trim_end_matches(',').parse().ok())
        .collect();
    kf.sort_by(f64::total_cmp);
    Ok(kf)
}

/// Start of a format's first packet (`start_time`), seconds.
fn start_time(file: &Path, stream: Option<&str>) -> Result<f64> {
    let mut cmd = tool("ffprobe");
    cmd.args(["-v", "error"]);
    match stream {
        Some(s) => cmd.args(["-select_streams", s, "-show_entries", "stream=start_time"]),
        None => cmd.args(["-show_entries", "format=start_time"]),
    };
    cmd.args(["-of", "csv=p=0"]).arg(file);
    let out = run(cmd, "ffprobe")?;
    out.lines()
        .find_map(|l| l.trim().trim_end_matches(',').parse().ok())
        .ok_or_else(|| anyhow!("no start time in {}", file.display()))
}

/// The earliest presentation time among a stream's first packets, as stored: unlike the
/// stream's start time, not hidden by an MP4 edit list.
fn first_pts(file: &Path, stream: &str) -> Result<f64> {
    let mut cmd = tool("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        stream,
        "-show_entries",
        "packet=pts_time",
        "-read_intervals",
        "%+#60",
        "-of",
        "csv=p=0",
    ])
    .arg(file);
    let out = run(cmd, "ffprobe")?;
    out.lines()
        .filter_map(|l| l.trim().trim_end_matches(',').parse::<f64>().ok())
        .reduce(f64::min)
        .ok_or_else(|| anyhow!("no packets in {}", file.display()))
}

/// The keyframe where the game starts. With the game start known (`near`, from the recorder)
/// the keyframe within a second of it; otherwise the first keyframe off the regular spacing
/// in the first four minutes, which is the jump from the loading screen to the game.
pub fn scene_keyframe(kf: &[f64], near: Option<f64>) -> Option<f64> {
    if let Some(g) = near {
        return kf
            .iter()
            .copied()
            .filter(|k| (k - g).abs() <= 1.0)
            .min_by(|a, b| (a - g).abs().total_cmp(&(b - g).abs()));
    }
    let gaps: Vec<f64> = kf.windows(2).map(|w| w[1] - w[0]).collect();
    // the regular spacing: the most common gap, to a tenth of a second
    let mut counts: std::collections::HashMap<i64, usize> = Default::default();
    for g in &gaps {
        *counts.entry((g * 10.0).round() as i64).or_default() += 1;
    }
    let (regular, n) = counts.into_iter().max_by_key(|(_, n)| *n)?;
    if n < 3 {
        return None;
    }
    let regular = regular as f64 / 10.0;
    kf.windows(2)
        .find(|w| w[1] > 3.0 && w[1] < 240.0 && ((w[1] - w[0]) - regular).abs() > 0.15)
        .map(|w| w[1])
}

/// Where to cut the start off: the game-start keyframe, or (the game start known but no
/// keyframe near it) the last keyframe before it, keeping a few seconds of loading screen.
pub fn cut_point(kf: &[f64], game_start: Option<f64>) -> f64 {
    if let Some(k) = scene_keyframe(kf, game_start) {
        return k;
    }
    match game_start {
        Some(g) => kf.iter().copied().filter(|k| *k <= g).fold(0.0, f64::max),
        None => 0.0,
    }
}

/// The keyframe-aligned stretches to re-encode so every window (start, end) is covered:
/// from the keyframe at or before the start to the keyframe after the end (None: to the end
/// of the video). Overlapping and touching stretches are merged; none starts before `cut`.
pub fn stretches(kf: &[f64], cut: f64, windows: &[(f64, f64)]) -> Vec<(f64, Option<f64>)> {
    let mut out: Vec<(f64, Option<f64>)> = Vec::new();
    let mut ws: Vec<(f64, f64)> = windows
        .iter()
        .copied()
        .filter(|(a, b)| b > a && *b > cut)
        .collect();
    ws.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (a, b) in ws {
        let start = kf
            .iter()
            .copied()
            .filter(|k| *k <= a.max(cut) + 1e-6 && *k >= cut - 1e-6)
            .fold(cut, f64::max);
        let end = kf.iter().copied().find(|k| *k >= b - 1e-6);
        match out.last_mut() {
            Some((_, last_end)) if last_end.is_none_or(|e| start <= e + 1e-6) => {
                *last_end = match (*last_end, end) {
                    (Some(x), Some(y)) => Some(x.max(y)),
                    _ => None,
                };
            }
            _ => out.push((start, end)),
        }
    }
    out
}

/// A panel drawn over the video: the PNG, and when (seconds of the original recording).
#[derive(Debug, Clone)]
pub struct Overlay {
    pub png: PathBuf,
    pub start: f64,
    pub duration: f64,
}

pub struct Job<'a> {
    pub src: &'a Path,
    pub work: &'a Path,
    pub out: &'a Path,
    pub cut: f64,
    pub keyframes: &'a [f64],
    pub overlays: Vec<Overlay>,
    /// Blur and darken the game under the intro panels, (start, end) of the original.
    pub blur: Option<(f64, f64)>,
    /// Chapters in the edited video's time.
    pub chapters: Vec<(f64, String)>,
    /// Written into the edited video as its [`TAG`].
    pub mark: EditMark,
    /// Set when the work is to end: a game starts.
    pub stop: &'a AtomicBool,
}

fn secs(t: f64) -> String {
    format!("{t:.6}")
}

/// The filter graph for one re-encoded piece. `shift` turns original seconds into the
/// piece's timestamps; overlay inputs are numbered from 1.
fn filter_graph(
    info: &VideoInfo,
    overlays: &[&Overlay],
    blur: Option<(f64, f64)>,
    shift: f64,
) -> String {
    let mut g = Vec::new();
    let mut last = "0:v".to_string();
    if let Some((s, e)) = blur {
        let (s, e) = (s + shift, e + shift);
        g.push(format!(
            "[0:v]split[a][b];[b]boxblur=18:2,eq=brightness=-0.12,format=yuva420p,\
             fade=t=in:st={}:d=0.4:alpha=1,fade=t=out:st={}:d=0.4:alpha=1[bl];\
             [a][bl]overlay=enable='between(t,{},{})'[bg]",
            secs(s),
            secs(e - 0.4),
            secs(s),
            secs(e + 0.05)
        ));
        last = "bg".into();
    }
    for (i, o) in overlays.iter().enumerate() {
        let k = i + 1;
        g.push(format!(
            "[{k}:v]scale={}:{},format=rgba,fade=t=in:st=0:d=0.3:alpha=1,fade=t=out:st={}:d=0.35:alpha=1,setpts=PTS+{}/TB[o{k}];\
             [{last}][o{k}]overlay=eof_action=pass[v{k}]",
            info.width,
            info.height,
            secs((o.duration - 0.35).max(0.0)),
            secs(o.start + shift)
        ));
        last = format!("v{k}");
    }
    g.push(format!("[{last}]format={}[out]", info.pix_fmt));
    g.join(";")
}

/// Encoder settings for a piece, GPU first (NVIDIA), then the CPU.
fn encoders(info: &VideoInfo) -> Result<Vec<Vec<String>>> {
    let rate = info.bit_rate.max(4_000_000);
    let gpu_rate = |codec: &str, profile: &str| -> Vec<String> {
        let mut v: Vec<String> = vec!["-c:v".into(), codec.into()];
        if !profile.is_empty() {
            v.extend(["-profile:v".into(), profile.into()]);
        }
        v.extend(
            [
                "-preset",
                "p5",
                "-rc",
                "vbr",
                "-cq",
                "19",
                "-b:v",
                &rate.to_string(),
                "-maxrate",
                &(rate * 3).to_string(),
                "-bufsize",
                &(rate * 3).to_string(),
                "-bf",
                "2",
                "-g",
                "250",
                "-forced-idr",
                "1",
            ]
            .map(String::from),
        );
        v
    };
    let cpu = |codec: &str| -> Vec<String> {
        [
            "-c:v", codec, "-preset", "veryfast", "-crf", "18", "-g", "250", "-bf", "2",
        ]
        .map(String::from)
        .to_vec()
    };
    Ok(match info.codec.as_str() {
        "h264" => vec![gpu_rate("h264_nvenc", "high"), cpu("libx264")],
        "hevc" => vec![gpu_rate("hevc_nvenc", ""), cpu("libx265")],
        c => bail!("recordings in {c} are not edited"),
    })
}

/// FFMETADATA chapters, each lasting to the next (the last to `end`).
pub fn chapter_file(chapters: &[(f64, String)], end: f64) -> String {
    let esc = |s: &str| {
        s.replace('\\', "\\\\")
            .replace('=', "\\=")
            .replace(';', "\\;")
            .replace('#', "\\#")
            .replace('\n', " ")
    };
    let mut s = String::from(";FFMETADATA1\n");
    for (i, (t, title)) in chapters.iter().enumerate() {
        let next = chapters.get(i + 1).map(|c| c.0).unwrap_or(end).max(*t);
        s.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle={}\n",
            (t * 1000.0).round() as i64,
            (next * 1000.0).round() as i64,
            esc(title)
        ));
    }
    s
}

/// Make the edited copy. Takes a minute or so: the recording is read twice and written once,
/// plus a few seconds of encoding per panel.
pub fn make(job: &Job, info: &VideoInfo) -> Result<()> {
    let parts_dir = job.work.join("parts");
    let _ = std::fs::remove_dir_all(&parts_dir);
    std::fs::create_dir_all(&parts_dir)?;

    let windows: Vec<(f64, f64)> = job
        .overlays
        .iter()
        .map(|o| (o.start, o.start + o.duration))
        .chain(job.blur)
        .filter(|(_, e)| *e <= info.duration)
        .collect();
    let stretches = stretches(job.keyframes, job.cut, &windows);

    // split into pieces at the cut and at each stretch's ends, without re-encoding
    let mut bounds: Vec<f64> = Vec::new();
    if job.cut > 0.0 {
        bounds.push(job.cut);
    }
    for (s, e) in &stretches {
        bounds.push(*s);
        if let Some(e) = e {
            bounds.push(*e);
        }
    }
    bounds.sort_by(f64::total_cmp);
    bounds.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    bounds.retain(|b| *b > 1e-3);
    // a piece is [starts[i], starts[i+1])
    let starts: Vec<f64> = std::iter::once(0.0).chain(bounds.iter().copied()).collect();
    let mut cmd = tool("ffmpeg");
    cmd.args(["-hide_banner", "-v", "error", "-y", "-i"])
        .arg(job.src)
        .args(["-map", "0:v", "-c", "copy"]);
    if !bounds.is_empty() {
        let times: Vec<String> = bounds.iter().map(|b| format!("{:.3}", b - 0.01)).collect();
        cmd.args([
            "-f",
            "segment",
            "-segment_format",
            "mpegts",
            "-reset_timestamps",
            "0",
            "-segment_times",
        ])
        .arg(times.join(","));
        cmd.arg(parts_dir.join("p%03d.ts"));
    } else {
        cmd.args(["-f", "mpegts"]).arg(parts_dir.join("p000.ts"));
    }
    run_until(cmd, "splitting the video", job.stop)?;
    let part = |i: usize| parts_dir.join(format!("p{i:03}.ts"));
    if !part(starts.len() - 1).is_file() {
        bail!("splitting the video gave fewer pieces than planned");
    }

    // re-encode the pieces under the panels
    let mut pieces: Vec<PathBuf> = Vec::new();
    for (i, s) in starts.iter().enumerate() {
        if *s + 1e-3 < job.cut {
            continue; // the loading screen
        }
        let end = starts.get(i + 1).copied().unwrap_or(f64::MAX);
        let edited = stretches.iter().any(|(a, _)| (a - s).abs() < 1e-3)
            || stretches
                .iter()
                .any(|(a, e)| *a <= *s + 1e-3 && e.is_none_or(|e| e >= end - 1e-3));
        if !edited {
            pieces.push(part(i));
            continue;
        }
        let shift = start_time(&part(i), None)? - s;
        let ovs: Vec<&Overlay> = job
            .overlays
            .iter()
            .filter(|o| o.start < end && o.start + o.duration > *s)
            .collect();
        let blur = job.blur.filter(|(a, b)| *a < end && *b > *s);
        let graph = filter_graph(info, &ovs, blur, shift);
        let out = parts_dir.join(format!("e{i:03}.ts"));
        let mut last_err = None;
        for enc in encoders(info)? {
            let mut cmd = tool("ffmpeg");
            cmd.args(["-hide_banner", "-v", "error", "-y", "-copyts", "-i"])
                .arg(part(i));
            for o in &ovs {
                cmd.args([
                    "-loop",
                    "1",
                    "-framerate",
                    &info.fps,
                    "-t",
                    &secs(o.duration),
                    "-i",
                ])
                .arg(&o.png);
            }
            cmd.args(["-filter_complex", &graph, "-map", "[out]"])
                .args(&enc)
                .args([
                    "-pix_fmt",
                    &info.pix_fmt,
                    "-fps_mode",
                    "passthrough",
                    "-muxdelay",
                    "0",
                    "-muxpreload",
                    "0",
                ])
                .arg(&out);
            match run_until(cmd, &format!("encoding with {}", enc[1]), job.stop) {
                Ok(_) => {
                    last_err = None;
                    break;
                }
                Err(e) => {
                    log::warn!("youtube: {e:#}");
                    last_err = Some(e);
                }
            }
        }
        if let Some(e) = last_err {
            return Err(e);
        }
        pieces.push(out);
    }

    // join, with the audio cut at the same frame and the chapters
    let chapters = job.work.join("chapters.txt");
    std::fs::write(
        &chapters,
        chapter_file(&job.chapters, info.duration - job.cut),
    )?;
    let concat = format!(
        "concat:{}",
        pieces
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("|")
    );
    let mux = |lead: f64| -> Result<()> {
        let mut cmd = tool("ffmpeg");
        // ffmpeg starts each input at 0 by itself, so the pieces' timestamps (the recording's,
        // plus the transport stream's offset) need no shifting here: an -itsoffset would shift
        // them twice and leave the video seconds early in players that honour the edit list
        cmd.args(["-hide_banner", "-v", "error", "-y", "-i", &concat]);
        // the video's first frame is shown `lead` seconds in (B-frame delay): the audio follows
        let a = job.cut - lead;
        if a >= 0.0 {
            cmd.args(["-ss", &secs(a)]);
        } else {
            cmd.args(["-itsoffset", &secs(-a)]);
        }
        cmd.arg("-i").arg(job.src).arg("-i").arg(&chapters);
        cmd.args([
            "-map",
            "0:v",
            "-map",
            "1:a?",
            "-map_metadata",
            "1",
            "-map_chapters",
            "2",
            "-c",
            "copy",
            "-metadata",
        ])
        .arg(format!("{TAG}={}", tag_value(&job.mark)))
        // the tag is not one MP4 knows: written as a custom key
        .args(["-movflags", "+faststart+use_metadata_tags"])
        .arg(job.out);
        run_until(cmd, "joining the video", job.stop).map(|_| ())
    };
    mux(0.0)?;
    let lead = start_time(job.out, Some("v:0")).unwrap_or(0.0);
    if lead.abs() > 0.0005 {
        mux(lead)?;
    }
    let _ = std::fs::remove_dir_all(&parts_dir);

    // sound and picture must start together, or the upload plays out of sync
    let (v, a) = (
        first_pts(job.out, "v:0")?,
        first_pts(job.out, "a:0").unwrap_or(0.0),
    );
    if v.abs() > 0.1 || (v - a).abs() > 0.1 {
        let _ = std::fs::remove_file(job.out);
        bail!("the edited video came out of sync (picture starts at {v:.3} s, sound at {a:.3} s)");
    }
    Ok(())
}

/// Seconds of the edited video for a chapter of the recording: `video_time` when the chapter is
/// in the recording's time, otherwise it is in game time (older recordings).
pub fn shift_chapters(
    chapters: &[(f64, String)],
    cut: f64,
    game_start: f64,
    video_time: bool,
) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = Vec::new();
    for (i, (t, title)) in chapters.iter().enumerate() {
        let at = if video_time {
            t - cut
        } else {
            t + game_start - cut
        };
        let at = if i == 0 { 0.0 } else { at.max(0.0) };
        if out.last().is_some_and(|(p, _)| at <= *p) && i > 0 {
            // pushed onto the one before by the cut: the later title wins
            out.pop();
        }
        out.push((at, title.clone()));
    }
    if out.first().is_some_and(|(t, _)| *t > 0.0) {
        out[0].0 = 0.0;
    }
    out
}

/// Check an edited video before it replaces its recording: readable, the same picture, tagged,
/// and as long as the recording less the cut (give or take a few seconds of rounding at the
/// ends).
pub fn verify(edited: &Path, original: &VideoInfo, cut: f64) -> Result<()> {
    let e = probe(edited).context("reading the edited video")?;
    let expected = original.duration - cut;
    if e.edited.is_none() {
        bail!("the edited video lacks its {TAG} tag");
    }
    if e.codec != original.codec || e.width != original.width || e.height != original.height {
        bail!(
            "the edited video is {} {}x{}, the recording {} {}x{}",
            e.codec,
            e.width,
            e.height,
            original.codec,
            original.width,
            original.height
        );
    }
    if !(e.duration > 0.0 && (e.duration - expected).abs() <= 3.0) {
        bail!(
            "the edited video lasts {:.1} s, expected {:.1} s",
            e.duration,
            expected
        );
    }
    Ok(())
}

/// Put the edited video in the recording's place, under the recording's name: a rename on the
/// same drive, so at every moment one of the two is there in full. The recording's dates are
/// kept, so lists sorted by date don't change. On failure (the recording open in a player)
/// both files are left as they were.
pub fn replace(original: &Path, edited: &Path) -> Result<()> {
    if let Ok(meta) = std::fs::metadata(original) {
        let mut times = std::fs::FileTimes::new();
        if let Ok(t) = meta.modified() {
            times = times.set_modified(t);
        }
        if let Ok(t) = meta.accessed() {
            times = times.set_accessed(t);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileTimesExt;
            if let Ok(t) = meta.created() {
                times = times.set_created(t);
            }
        }
        let set = std::fs::OpenOptions::new()
            .write(true)
            .open(edited)
            .and_then(|f| f.set_times(times));
        if let Err(e) = set {
            log::warn!("youtube: keeping the dates of {}: {e}", original.display());
        }
    }
    std::fs::rename(edited, original).with_context(|| {
        format!(
            "replacing {} with its edited version (is it open in a player?)",
            original.display()
        )
    })
}

pub fn edited_name(src: &Path) -> Result<PathBuf> {
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .context("file name")?;
    Ok(PathBuf::from(format!("{stem}.youtube.mp4")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(extra: &[f64]) -> Vec<f64> {
        let mut kf: Vec<f64> = (0..250).map(|i| i as f64 * 8.333333).collect();
        kf.extend_from_slice(extra);
        kf.sort_by(f64::total_cmp);
        kf
    }

    #[test]
    #[cfg(unix)]
    fn a_program_ends_when_it_is_told_to() {
        let sh = |script: &str| {
            let mut c = Command::new("sh");
            c.args(["-c", script]);
            c
        };
        let go = AtomicBool::new(false);
        assert_eq!(run_until(sh("echo done"), "x", &go).unwrap(), "done\n");
        assert!(run_until(sh("echo no >&2; exit 1"), "x", &go).is_err());
        let started = std::time::Instant::now();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(30));
                go.store(true, Ordering::SeqCst);
            });
            assert!(run_until(sh("exec sleep 5"), "x", &go).is_err());
        });
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn the_game_start_is_the_odd_keyframe() {
        let kf = grid(&[79.2]);
        assert_eq!(scene_keyframe(&kf, None), Some(79.2));
        assert_eq!(scene_keyframe(&kf, Some(79.02)), Some(79.2));
        assert_eq!(
            scene_keyframe(&grid(&[]), None),
            None,
            "no scene change found"
        );
        assert!(
            (cut_point(&grid(&[]), Some(79.0)) - 75.0).abs() < 1e-4,
            "else the keyframe before"
        );
        assert_eq!(cut_point(&grid(&[]), None), 0.0);
    }

    #[test]
    fn stretches_snap_to_keyframes_and_merge() {
        let kf = grid(&[79.2]);
        // intro 79.2..89.25, a notice at 600..603.5, another at 603.8..607.3
        let s = stretches(&kf, 79.2, &[(79.2, 89.25), (600.0, 603.5), (603.8, 607.3)]);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-2;
        assert_eq!(s.len(), 2);
        assert!(near(s[0].0, 79.2) && near(s[0].1.unwrap(), 91.666663));
        assert!(
            near(s[1].0, 600.0) && near(s[1].1.unwrap(), 608.333),
            "{s:?}"
        );
        // a window past the last keyframe runs to the end
        let tail = stretches(&kf[..40], 0.0, &[(330.0, 334.0)]);
        assert_eq!(tail[0].1, None);
    }

    #[test]
    fn chapters_follow_the_cut() {
        let ch = vec![
            (0.0, "Start".to_string()),
            (30.0, "Minions spawn".into()),
            (272.3, "Death: Caitlyn".into()),
        ];
        // older recording: chapters in game time; the game starts 79.0 s in, cut at 79.2
        let old = shift_chapters(&ch, 79.2, 79.0, false);
        assert!((old[1].0 - 29.8).abs() < 1e-6 && (old[2].0 - 272.1).abs() < 1e-6);
        // newer: chapters in video time
        let ch2 = vec![(0.0, "Start".to_string()), (109.0, "Minions spawn".into())];
        let new = shift_chapters(&ch2, 79.2, 79.0, true);
        assert_eq!(new[0], (0.0, "Start".to_string()));
        assert!((new[1].0 - 29.8).abs() < 1e-6);
        // one pushed onto the start replaces it
        let early = shift_chapters(
            &[
                (0.0, "Start".into()),
                (40.0, "Loading".into()),
                (200.0, "Fight".into()),
            ],
            79.2,
            79.0,
            true,
        );
        assert_eq!(
            early.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(),
            ["Loading", "Fight"]
        );
        assert_eq!(early[0].0, 0.0);
    }

    #[test]
    fn the_tag_round_trips() {
        let m = EditMark {
            cut: 79.2,
            game_start: Some(79.0),
        };
        assert_eq!(tag_value(&m), "v1 cut=79.200 game_start=79.000");
        assert_eq!(parse_tag(&tag_value(&m)), m);
        let none = EditMark {
            cut: 0.0,
            game_start: None,
        };
        assert_eq!(parse_tag(&tag_value(&none)), none);
        // anything at all still means edited
        assert_eq!(parse_tag("garbled").cut, 0.0);
    }

    #[test]
    fn chapter_file_escapes_titles() {
        let s = chapter_file(&[(0.0, "Start".into()), (12.5, "Kill; a=b".into())], 20.0);
        assert!(s.starts_with(";FFMETADATA1\n"));
        assert!(s.contains("START=12500\nEND=20000\ntitle=Kill\\; a\\=b\n"));
        assert!(s.contains("START=0\nEND=12500\n"));
    }

    #[test]
    fn filter_graph_chains_blur_and_panels() {
        let info = VideoInfo {
            codec: "h264".into(),
            width: 2560,
            height: 1440,
            fps: "30/1".into(),
            pix_fmt: "yuv420p".into(),
            bit_rate: 12_000_000,
            duration: 1746.3,
            edited: None,
        };
        let o = Overlay {
            png: "runes.png".into(),
            start: 79.2,
            duration: 5.0,
        };
        let g = filter_graph(&info, &[&o], Some((79.2, 89.2)), 1.466667);
        assert!(g.contains("[1:v]scale=2560:1440"));
        assert!(g.contains("setpts=PTS+80.666667/TB[o1]"));
        assert!(g.contains("[bg][o1]overlay=eof_action=pass[v1]"));
        assert!(g.ends_with("[v1]format=yuv420p[out]"));
    }
}
