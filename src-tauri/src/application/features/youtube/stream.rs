//! Playing an uploaded video from YouTube when its recording is gone from disk, the way mpv
//! does: yt-dlp finds the video's stream links, and the player plays them through the relay
//! (see relay.rs). Above 360p YouTube sends the picture and the sound separately, so there are
//! two links, played in step.

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const DOWNLOAD_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
/// YouTube changes now and then and yt-dlp follows: look for a new one this often.
const UPDATE_EVERY: Duration = Duration::from_secs(3 * 24 * 3600);
/// Stream links expire after about six hours; ask again well before.
const LINKS_LAST: Duration = Duration::from_secs(3 * 3600);
/// H.264 picture (plays in the app's webview, unlike VP9 or AV1 at some sizes) with AAC sound;
/// else one file with both.
const FORMAT: &str =
    "bv*[vcodec^=avc1][height<=1440]+ba[ext=m4a]/bv*[vcodec^=avc1]+ba/b[ext=mp4]/b";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StreamLinks {
    /// The picture, or picture and sound when `audio` is None.
    pub video: String,
    pub audio: Option<String>,
    pub height: Option<u32>,
}

pub struct YtDlp {
    exe: PathBuf,
    http: reqwest::Client,
    links: Mutex<HashMap<String, (StreamLinks, Instant)>>,
    /// One download or update at a time.
    fetching: tokio::sync::Mutex<()>,
}

impl YtDlp {
    pub fn new(tools_dir: &Path, http: reqwest::Client) -> Self {
        Self {
            exe: tools_dir.join("yt-dlp.exe"),
            http,
            links: Mutex::new(HashMap::new()),
            fetching: tokio::sync::Mutex::new(()),
        }
    }

    /// The stream links of a YouTube video.
    pub async fn links(&self, video_id: &str) -> Result<StreamLinks> {
        if let Some((l, at)) = self.links.lock().unwrap().get(video_id) {
            if at.elapsed() < LINKS_LAST {
                return Ok(l.clone());
            }
        }
        self.ensure().await?;
        let exe = self.exe.clone();
        let url = super::uploads::video_url(video_id);
        let out = tokio::task::spawn_blocking(move || {
            let mut cmd = command(&exe);
            cmd.args(["-J", "--no-warnings", "--no-playlist", "-f", FORMAT]);
            // Without a JavaScript runtime yt-dlp falls back to clients whose links YouTube
            // refuses part way through; Node works (yt-dlp looks for Deno by itself).
            if has_node() {
                cmd.args(["--js-runtimes", "node"]);
            }
            cmd.arg(&url).output()
        })
        .await?
        .context("starting yt-dlp")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err
                .lines()
                .rev()
                .find(|l| l.contains("ERROR"))
                .unwrap_or(err.trim());
            bail!("yt-dlp: {}", line.trim());
        }
        let json: Value = serde_json::from_slice(&out.stdout).context("reading yt-dlp's answer")?;
        let links = links_from(&json).ok_or_else(|| anyhow!("yt-dlp found no stream to play"))?;
        self.links
            .lock()
            .unwrap()
            .insert(video_id.to_string(), (links.clone(), Instant::now()));
        Ok(links)
    }

    /// Drops a video's links, refused by YouTube: the next ask fetches fresh ones.
    pub fn forget(&self, video_id: &str) {
        self.links.lock().unwrap().remove(video_id);
    }

    /// yt-dlp on disk: downloaded the first time, updated every few days.
    async fn ensure(&self) -> Result<()> {
        let _one = self.fetching.lock().await;
        let age = std::fs::metadata(&self.exe)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        match age {
            None => self.download().await,
            Some(age) if age > UPDATE_EVERY => {
                // an update that fails leaves the old one, which most likely still works
                if let Err(e) = self.download().await {
                    log::warn!("yt-dlp: update failed, keeping the old one: {e:#}");
                }
                Ok(())
            }
            Some(_) => Ok(()),
        }
    }

    async fn download(&self) -> Result<()> {
        log::info!("yt-dlp: downloading {DOWNLOAD_URL}");
        let bytes = self
            .http
            .get(DOWNLOAD_URL)
            .timeout(Duration::from_secs(300))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        if bytes.len() < 1_000_000 || !bytes.starts_with(b"MZ") {
            bail!(
                "the yt-dlp download is not a program ({} bytes)",
                bytes.len()
            );
        }
        if let Some(dir) = self.exe.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.exe.with_extension("exe.part");
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &self.exe).context("putting yt-dlp in place")?;
        log::info!("yt-dlp: {} bytes at {}", bytes.len(), self.exe.display());
        Ok(())
    }
}

fn has_node() -> bool {
    command(Path::new("node"))
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn command(exe: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// The links in yt-dlp's `-J` answer: two `requested_formats` (picture, sound) or one `url`.
fn links_from(json: &Value) -> Option<StreamLinks> {
    let url = |f: &Value| f.get("url").and_then(Value::as_str).map(str::to_string);
    let height = |f: &Value| f.get("height").and_then(Value::as_u64).map(|h| h as u32);
    if let Some(formats) = json.get("requested_formats").and_then(Value::as_array) {
        let has = |f: &&Value, k: &str| {
            f.get(k)
                .and_then(Value::as_str)
                .is_some_and(|c| c != "none")
        };
        let video = formats.iter().find(|f| has(f, "vcodec"))?;
        let audio = formats
            .iter()
            .find(|f| has(f, "acodec") && !has(f, "vcodec"));
        return Some(StreamLinks {
            video: url(video)?,
            audio: audio.and_then(url),
            height: height(video),
        });
    }
    Some(StreamLinks {
        video: url(json)?,
        audio: None,
        height: height(json),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picture_and_sound_come_as_two_links() {
        let j = json!({ "requested_formats": [
            { "url": "https://v", "vcodec": "avc1.640032", "acodec": "none", "height": 1440 },
            { "url": "https://a", "vcodec": "none", "acodec": "mp4a.40.2" },
        ]});
        assert_eq!(
            links_from(&j),
            Some(StreamLinks {
                video: "https://v".into(),
                audio: Some("https://a".into()),
                height: Some(1440)
            })
        );
    }

    #[test]
    fn one_file_with_both_is_one_link() {
        let j = json!({ "url": "https://b", "vcodec": "avc1", "acodec": "mp4a", "height": 360 });
        let l = links_from(&j).unwrap();
        assert_eq!(
            (l.video.as_str(), l.audio, l.height),
            ("https://b", None, Some(360))
        );
    }
}
