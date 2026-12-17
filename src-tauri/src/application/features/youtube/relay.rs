//! A small local server between the player and YouTube's stream links. A video element asks
//! for `bytes=0-` and reads on, but YouTube answers only bounded ranges, and a link that was
//! asked for an open range is refused from then on. So each request the player makes is answered
//! with one chunk of at most `CHUNK` bytes from where it asked; the player asks again for the
//! rest. A refused link (expired or blocked) is replaced with fresh ones from yt-dlp once.

use anyhow::{Context, Result};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::stream::YtDlp;

const CHUNK: u64 = 4 * 1024 * 1024;
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

pub struct Relay {
    ytdlp: Arc<YtDlp>,
    http: reqwest::Client,
    port: tokio::sync::OnceCell<u16>,
}

/// What the player asked for: `/yt/<video id>/<video|audio>`, from byte `start` (to `end`).
#[derive(Debug, PartialEq)]
struct Ask {
    id: String,
    audio: bool,
    head: bool,
    start: u64,
    end: Option<u64>,
}

impl Relay {
    pub fn new(ytdlp: Arc<YtDlp>, http: reqwest::Client) -> Arc<Self> {
        Arc::new(Self {
            ytdlp,
            http,
            port: tokio::sync::OnceCell::new(),
        })
    }

    /// The video's stream links, from yt-dlp (kept for a while).
    pub async fn links(&self, video_id: &str) -> Result<super::stream::StreamLinks> {
        self.ytdlp.links(video_id).await
    }

    /// The local address the player plays a YouTube video's picture or sound from.
    pub async fn url(self: &Arc<Self>, video_id: &str, audio: bool) -> Result<String> {
        let port = self.start().await?;
        let kind = if audio { "audio" } else { "video" };
        Ok(format!("http://127.0.0.1:{port}/yt/{video_id}/{kind}"))
    }

    async fn start(self: &Arc<Self>) -> Result<u16> {
        let me = self.clone();
        self.port
            .get_or_try_init(|| async move {
                let listener = TcpListener::bind("127.0.0.1:0")
                    .await
                    .context("starting the YouTube relay")?;
                let port = listener.local_addr()?.port();
                log::info!("youtube relay: on 127.0.0.1:{port}");
                tokio::spawn(async move {
                    loop {
                        let Ok((conn, _)) = listener.accept().await else {
                            continue;
                        };
                        let me = me.clone();
                        tokio::spawn(async move {
                            if let Err(e) = me.serve(conn).await {
                                log::debug!("youtube relay: {e:#}");
                            }
                        });
                    }
                });
                Ok(port)
            })
            .await
            .copied()
    }

    async fn serve(&self, mut conn: TcpStream) -> Result<()> {
        let mut buf = Vec::with_capacity(2048);
        let mut tmp = [0u8; 2048];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = conn.read(&mut tmp).await?;
            if n == 0 || buf.len() > 16 * 1024 {
                return Ok(());
            }
            buf.extend_from_slice(&tmp[..n]);
        }
        let Some(ask) = parse(&String::from_utf8_lossy(&buf)) else {
            conn.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await?;
            return Ok(());
        };

        for attempt in 0..2 {
            let links = match self.ytdlp.links(&ask.id).await {
                Ok(l) => l,
                Err(e) => {
                    log::warn!("youtube relay: links of {}: {e:#}", ask.id);
                    break;
                }
            };
            let url = if ask.audio {
                match links.audio {
                    Some(a) => a,
                    None => break,
                }
            } else {
                links.video
            };
            let total = clen(&url);
            if total.is_some_and(|t| ask.start >= t) {
                let t = total.unwrap_or(0);
                let head = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{t}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                conn.write_all(head.as_bytes()).await?;
                return Ok(());
            }
            let mut end = ask.start + CHUNK - 1;
            if let Some(e) = ask.end {
                end = end.min(e);
            }
            if let Some(t) = total {
                end = end.min(t - 1);
            }
            let resp = self
                .http
                .get(&url)
                .header("Range", format!("bytes={}-{end}", ask.start))
                .header("User-Agent", USER_AGENT)
                .send()
                .await;
            let mut resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    log::warn!("youtube relay: {e}");
                    break;
                }
            };
            let status = resp.status().as_u16();
            if (status == 403 || status == 410) && attempt == 0 {
                log::info!(
                    "youtube relay: {} refused ({status}), asking yt-dlp again",
                    ask.id
                );
                self.ytdlp.forget(&ask.id);
                continue;
            }
            if status != 206 && status != 200 {
                log::warn!("youtube relay: {} answered {status}", ask.id);
                break;
            }
            let range = resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!(
                        "bytes {}-{end}/{}",
                        ask.start,
                        total.map_or("*".into(), |t| t.to_string())
                    )
                });
            let length = resp.content_length().unwrap_or(end - ask.start + 1);
            let kind = if ask.audio { "audio/mp4" } else { "video/mp4" };
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: {kind}\r\nAccept-Ranges: bytes\r\nContent-Range: {range}\r\nContent-Length: {length}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
            );
            conn.write_all(head.as_bytes()).await?;
            if !ask.head {
                while let Some(bytes) = resp.chunk().await? {
                    // the player moved on (a seek): it closed the connection
                    if conn.write_all(&bytes).await.is_err() {
                        return Ok(());
                    }
                }
            }
            return Ok(());
        }
        conn.write_all(
            b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .await?;
        Ok(())
    }
}

/// The request line and Range header of `GET /yt/<id>/<video|audio>`.
fn parse(request: &str) -> Option<Ask> {
    let mut lines = request.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?;
    if method != "GET" && method != "HEAD" {
        return None;
    }
    let path = first.next()?;
    let rest = path.strip_prefix("/yt/")?;
    let (id, kind) = rest.split_once('/')?;
    let id_ok = (6..=20).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let audio = match kind {
        "video" => false,
        "audio" => true,
        _ => return None,
    };
    if !id_ok {
        return None;
    }
    let mut start = 0;
    let mut end = None;
    for line in lines {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        if k.trim().eq_ignore_ascii_case("range") {
            if let Some((a, b)) = v
                .trim()
                .strip_prefix("bytes=")
                .and_then(|r| r.split_once('-'))
            {
                start = a.trim().parse().unwrap_or(0);
                end = b.trim().parse().ok();
            }
        }
    }
    Some(Ask {
        id: id.to_string(),
        audio,
        head: method == "HEAD",
        start,
        end,
    })
}

/// The stream's size in bytes, from its link's `clen` parameter.
fn clen(url: &str) -> Option<u64> {
    let i = url.find("clen=")?;
    let digits: String = url[i + 5..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok().filter(|&n: &u64| n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_player_asks_for() {
        let r = "GET /yt/pVP5lM2_HR4/video HTTP/1.1\r\nHost: x\r\nRange: bytes=1000-\r\n\r\n";
        assert_eq!(
            parse(r),
            Some(Ask {
                id: "pVP5lM2_HR4".into(),
                audio: false,
                head: false,
                start: 1000,
                end: None
            })
        );
        let r = "GET /yt/pVP5lM2_HR4/audio HTTP/1.1\r\nrange: bytes=0-99\r\n\r\n";
        let a = parse(r).unwrap();
        assert!(a.audio && a.start == 0 && a.end == Some(99));
    }

    #[test]
    fn serves_nothing_else() {
        assert_eq!(parse("GET /etc/passwd HTTP/1.1\r\n\r\n"), None);
        assert_eq!(parse("GET /yt/../../x/video HTTP/1.1\r\n\r\n"), None);
        assert_eq!(parse("POST /yt/pVP5lM2_HR4/video HTTP/1.1\r\n\r\n"), None);
        assert_eq!(parse("GET /yt/pVP5lM2_HR4/thumb HTTP/1.1\r\n\r\n"), None);
    }

    #[test]
    fn the_size_is_in_the_link() {
        assert_eq!(
            clen("https://x/videoplayback?a=1&clen=561017374&dur=1"),
            Some(561017374)
        );
        assert_eq!(clen("https://x/videoplayback?a=1"), None);
    }
}
