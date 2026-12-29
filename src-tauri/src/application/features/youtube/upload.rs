//! YouTube Data API v3 `videos.insert` with the resumable upload protocol:
//! one POST opens a session, then the rest of the file goes up in one streamed PUT with
//! `Content-Range` (Google advises against chunking: every chunk waits a round trip for its
//! answer, which held uploads to a few MB/s). After a failure or a pause, an empty PUT asks how
//! much arrived and the upload carries on from there.
//! <https://developers.google.com/youtube/v3/guides/using_resumable_upload_protocol>

use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::io::SeekFrom;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use super::metadata::VideoMeta;
use super::retry::Listed;

const INSERT_URL: &str =
    "https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status";

#[derive(Debug, Clone, PartialEq)]
pub enum UploadError {
    /// Network trouble, 5xx, 429: try again later.
    Retry(String),
    /// The daily API quota or the channel's upload limit: wait for tomorrow.
    Quota(String),
    /// The access token expired or was revoked.
    Auth(String),
    /// The upload session is gone: start a new one.
    SessionGone,
    /// Retrying will not help (bad metadata, a forbidden request).
    Fatal(String),
}

impl std::fmt::Display for UploadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UploadError::Retry(m)
            | UploadError::Quota(m)
            | UploadError::Auth(m)
            | UploadError::Fatal(m) => {
                write!(f, "{m}")
            }
            UploadError::SessionGone => write!(f, "the upload session expired"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// YouTube has the bytes before this offset.
    Next(u64),
    Done(String),
}

/// The JSON body that opens the session.
pub fn insert_body(meta: &VideoMeta, privacy: &str) -> Value {
    json!({
        "snippet": {
            "title": meta.title,
            "description": meta.description,
            "tags": meta.tags,
            "categoryId": "20", // Gaming
        },
        "status": {
            "privacyStatus": super::config::privacy(privacy),
            "selfDeclaredMadeForKids": false,
            "embeddable": true,
        },
    })
}

/// `Range: bytes=0-524287` means the next byte to send is 524288; no header means none arrived.
pub fn next_offset(range: Option<&str>) -> Option<u64> {
    match range {
        None => Some(0),
        Some(r) => r
            .trim()
            .strip_prefix("bytes=")?
            .split('-')
            .nth(1)?
            .trim()
            .parse::<u64>()
            .ok()
            .map(|end| end + 1),
    }
}

/// Sort an error answer by what can be done about it.
pub fn classify(status: StatusCode, body: &str) -> UploadError {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let reason = v
        .pointer("/error/errors/0/reason")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let message = v
        .pointer("/error/message")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("HTTP {status}"));
    let text = if reason.is_empty() {
        message.clone()
    } else {
        format!("{message} ({reason})")
    };

    match (status.as_u16(), reason.as_str()) {
        (_, "quotaExceeded" | "dailyLimitExceeded" | "uploadLimitExceeded") => {
            UploadError::Quota(text)
        }
        (403, "rateLimitExceeded" | "userRateLimitExceeded") => UploadError::Retry(text),
        (401, _) => UploadError::Auth(text),
        (404 | 410, _) => UploadError::SessionGone,
        (s, _) if s == 408 || s == 429 || s >= 500 => {
            UploadError::Retry(format!("YouTube answered {s}: {text}"))
        }
        _ => UploadError::Fatal(text),
    }
}

fn net(e: reqwest::Error) -> UploadError {
    UploadError::Retry(format!("network: {e}"))
}

async fn finish(resp: reqwest::Response) -> Result<Step, UploadError> {
    let status = resp.status();
    if status == StatusCode::PERMANENT_REDIRECT {
        let range = resp
            .headers()
            .get(RANGE)
            .and_then(|h| h.to_str().ok())
            .map(str::to_string);
        return next_offset(range.as_deref())
            .map(Step::Next)
            .ok_or_else(|| UploadError::Retry(format!("unreadable Range header {range:?}")));
    }
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        return match v.get("id").and_then(Value::as_str) {
            Some(id) => Ok(Step::Done(id.to_string())),
            None => Err(UploadError::Fatal(
                "YouTube accepted the upload but sent no video id".into(),
            )),
        };
    }
    Err(classify(status, &body))
}

/// Open a session; returns its URI.
pub async fn start_session(
    http: &Client,
    token: &str,
    meta: &VideoMeta,
    privacy: &str,
    size: u64,
) -> Result<String, UploadError> {
    let resp = http
        .post(INSERT_URL)
        .bearer_auth(token)
        .header("X-Upload-Content-Length", size)
        .header("X-Upload-Content-Type", "video/mp4")
        .json(&insert_body(meta, privacy))
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(net)?;
    let status = resp.status();
    if status.is_success() {
        if let Some(uri) = resp.headers().get(LOCATION).and_then(|h| h.to_str().ok()) {
            return Ok(uri.to_string());
        }
        return Err(UploadError::Retry(
            "YouTube opened no upload session".into(),
        ));
    }
    let body = resp.text().await.unwrap_or_default();
    Err(classify(status, &body))
}

/// Ask how much of the file the session already has.
pub async fn query(http: &Client, token: &str, uri: &str, size: u64) -> Result<Step, UploadError> {
    let resp = http
        .put(uri)
        .bearer_auth(token)
        .header(CONTENT_LENGTH, 0)
        .header(CONTENT_RANGE, format!("bytes */{size}"))
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(net)?;
    finish(resp).await
}

/// How much is read from disk at a time while streaming.
const READ_BUF: usize = 1 << 20;

/// Stream the file from `offset` to its end in one request. `sent` counts the bytes handed to
/// the connection, for progress; dropping the returned future aborts the upload, and `query`
/// then says how much arrived.
pub async fn put_rest(
    http: &Client,
    token: &str,
    uri: &str,
    path: &Path,
    offset: u64,
    size: u64,
    sent: Arc<AtomicU64>,
) -> Result<Step, UploadError> {
    let mut f = tokio::fs::File::open(path)
        .await
        .map_err(|e| UploadError::Fatal(format!("reading {}: {e}", path.display())))?;
    f.seek(SeekFrom::Start(offset))
        .await
        .map_err(|e| UploadError::Fatal(format!("reading {}: {e}", path.display())))?;
    let remaining = size - offset;
    let stream =
        futures_util::stream::unfold((f, remaining, sent), |(mut f, left, sent)| async move {
            if left == 0 {
                return None;
            }
            let mut buf = vec![0u8; (READ_BUF as u64).min(left) as usize];
            match f.read(&mut buf).await {
                Ok(0) => Some((
                    Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "the file got shorter while uploading",
                    )),
                    (f, 0, sent),
                )),
                Ok(n) => {
                    buf.truncate(n);
                    sent.fetch_add(n as u64, Ordering::Relaxed);
                    Some((
                        Ok::<Vec<u8>, std::io::Error>(buf),
                        (f, left - n as u64, sent),
                    ))
                }
                Err(e) => Some((Err(e), (f, 0, sent))),
            }
        });
    let resp = http
        .put(uri)
        .bearer_auth(token)
        .header(CONTENT_TYPE, "video/mp4")
        .header(CONTENT_LENGTH, remaining)
        .header(CONTENT_RANGE, format!("bytes {offset}-{}/{size}", size - 1))
        .body(reqwest::Body::wrap_stream(stream))
        .send()
        .await
        .map_err(net)?;
    finish(resp).await
}

/// `status.uploadStatus` of each video ("processed", "uploaded", "failed", "rejected",
/// "deleted"). Videos no longer on the channel are left out. Costs 1 quota unit per 50 videos.
pub async fn video_statuses(
    http: &Client,
    token: &str,
    ids: &[String],
) -> anyhow::Result<std::collections::HashMap<String, String>> {
    let mut out = std::collections::HashMap::new();
    for batch in ids.chunks(50) {
        let v: Value = http
            .get("https://www.googleapis.com/youtube/v3/videos")
            .query(&[
                ("part", "status"),
                ("id", &batch.join(",")),
                ("maxResults", "50"),
            ])
            .bearer_auth(token)
            .timeout(Duration::from_secs(30))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        for item in v
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let (Some(id), Some(status)) = (
                item.get("id").and_then(Value::as_str),
                item.pointer("/status/uploadStatus").and_then(Value::as_str),
            ) {
                out.insert(id.to_string(), status.to_string());
            }
        }
    }
    Ok(out)
}

/// The channel's latest uploads, to see whether one got through that gave no answer. 2 quota units.
pub async fn latest(http: &Client, token: &str) -> Result<Vec<Listed>, UploadError> {
    let get = |query: String| async move {
        let resp = http
            .get(format!("https://www.googleapis.com/youtube/v3/{query}"))
            .bearer_auth(token)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(net)?;
        let status = resp.status();
        let body = resp.text().await.map_err(net)?;
        if status.is_success() {
            return Ok(serde_json::from_str(&body).unwrap_or(Value::Null));
        }
        Err(match classify(status, &body) {
            UploadError::SessionGone => UploadError::Fatal(format!("YouTube answered {status}")),
            e => e,
        })
    };
    let channel: Value = get("channels?part=contentDetails&mine=true".into()).await?;
    let list = channel
        .pointer("/items/0/contentDetails/relatedPlaylists/uploads")
        .and_then(Value::as_str)
        .ok_or_else(|| UploadError::Fatal("YouTube gave no list of uploads".into()))?;
    let query = format!("playlistItems?part=snippet&maxResults=50&playlistId={list}");
    Ok(listed(&get(query).await?))
}

fn listed(v: &Value) -> Vec<Listed> {
    let items = v.get("items").and_then(Value::as_array);
    let one = |i: &Value| {
        let s = |p: &str| i.pointer(p).and_then(Value::as_str);
        let at = chrono::DateTime::parse_from_rfc3339(s("/snippet/publishedAt")?).ok()?;
        Some((
            s("/snippet/resourceId/videoId")?.to_string(),
            s("/snippet/title")?.to_string(),
            at.timestamp(),
        ))
    };
    items.into_iter().flatten().filter_map(one).collect()
}

/// Why a video's description could not be changed.
#[derive(Debug)]
pub enum SnippetError {
    /// Signed in before overseer asked to edit videos: sign in again.
    Scope,
    /// Gone from YouTube, or not this account's.
    NotFound,
    Other(String),
}

impl std::fmt::Display for SnippetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SnippetError::Scope => write!(
                f,
                "sign in to YouTube again to let overseer edit video descriptions"
            ),
            SnippetError::NotFound => write!(f, "the video is not on YouTube (any more)"),
            SnippetError::Other(m) => write!(f, "{m}"),
        }
    }
}

async fn snippet_error(resp: reqwest::Response) -> SnippetError {
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let reason = v
        .pointer("/error/errors/0/reason")
        .and_then(Value::as_str)
        .unwrap_or("");
    match (status.as_u16(), reason) {
        (403, "insufficientPermissions" | "forbidden") => SnippetError::Scope,
        (403, _) if body.contains("insufficient") => SnippetError::Scope,
        (404, _) => SnippetError::NotFound,
        _ => SnippetError::Other(
            v.pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("HTTP {status}")),
        ),
    }
}

/// Rewrite a video's description with `change`, keeping its title, tags and category as they
/// are on YouTube (they may have been edited there). Needs the youtube.force-ssl scope.
pub async fn update_description(
    http: &Client,
    token: &str,
    id: &str,
    change: impl FnOnce(&str) -> String,
) -> Result<(), SnippetError> {
    let net = |e: reqwest::Error| SnippetError::Other(format!("network: {e}"));
    let resp = http
        .get("https://www.googleapis.com/youtube/v3/videos")
        .query(&[("part", "snippet"), ("id", id)])
        .bearer_auth(token)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(net)?;
    if !resp.status().is_success() {
        return Err(snippet_error(resp).await);
    }
    let v: Value = resp.json().await.map_err(net)?;
    let Some(snippet) = v.pointer("/items/0/snippet") else {
        return Err(SnippetError::NotFound);
    };
    let description = snippet
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut out = serde_json::Map::new();
    for key in [
        "title",
        "tags",
        "categoryId",
        "defaultLanguage",
        "defaultAudioLanguage",
    ] {
        if let Some(x) = snippet.get(key) {
            out.insert(key.into(), x.clone());
        }
    }
    out.insert("description".into(), Value::String(change(description)));
    let resp = http
        .put("https://www.googleapis.com/youtube/v3/videos")
        .query(&[("part", "snippet")])
        .bearer_auth(token)
        .timeout(Duration::from_secs(30))
        .json(&serde_json::json!({ "id": id, "snippet": out }))
        .send()
        .await
        .map_err(net)?;
    if !resp.status().is_success() {
        return Err(snippet_error(resp).await);
    }
    Ok(())
}

/// Set a video's thumbnail (a JPEG under 2 MB). YouTube refuses custom thumbnails until the
/// channel is verified (youtube.com/verify).
pub async fn set_thumbnail(
    http: &Client,
    token: &str,
    video_id: &str,
    jpeg: &std::path::Path,
) -> Result<(), String> {
    let bytes = tokio::fs::read(jpeg)
        .await
        .map_err(|e| format!("reading {}: {e}", jpeg.display()))?;
    let r = http
        .post("https://www.googleapis.com/upload/youtube/v3/thumbnails/set")
        .query(&[("videoId", video_id), ("uploadType", "media")])
        .bearer_auth(token)
        .header("Content-Type", "image/jpeg")
        .body(bytes)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if r.status().is_success() {
        return Ok(());
    }
    let status = r.status();
    let body = r.text().await.unwrap_or_default();
    let reason = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or(body);
    Err(if status.as_u16() == 403 {
        format!("{reason} (custom thumbnails need a verified channel: youtube.com/verify)")
    } else {
        format!("{status}: {reason}")
    })
}

/// What YouTube made of an uploaded video.
#[derive(Debug, Clone, PartialEq)]
pub enum VideoCheck {
    /// Still processing; ask again later.
    Pending,
    /// Processed and kept.
    Fine,
    /// Removed or rejected by YouTube, or deleted: the reason, for the user.
    Gone(String),
}

/// Read a `videos.list part=status` item.
pub fn video_check(item: &Value) -> VideoCheck {
    let s = |p: &str| item.pointer(p).and_then(Value::as_str).unwrap_or("");
    match s("/status/uploadStatus") {
        "processed" => VideoCheck::Fine,
        "rejected" => VideoCheck::Gone(match s("/status/rejectionReason") {
            "length" => "YouTube removed it for being longer than 15 minutes. Verify the channel at                          youtube.com/verify, then Retry."
                .into(),
            "duplicate" => "YouTube rejected it as a duplicate of a video already on the channel.".into(),
            "copyright" | "claim" => "YouTube removed it for copyright.".into(),
            "termsOfUse" | "inappropriate" => "YouTube removed it for breaking its rules.".into(),
            "uploaderAccountSuspended" | "uploaderAccountClosed" => "The channel is suspended or closed.".into(),
            r => format!("YouTube rejected it ({}).", if r.is_empty() { "no reason given" } else { r }),
        }),
        "failed" => VideoCheck::Gone(format!("YouTube could not process it ({}).", s("/status/failureReason"))),
        "deleted" => VideoCheck::Gone("The video was deleted from YouTube.".into()),
        _ => VideoCheck::Pending,
    }
}

/// The state of each video. A video YouTube does not return is gone (deleted).
pub async fn video_checks(
    http: &Client,
    token: &str,
    ids: &[String],
) -> anyhow::Result<std::collections::HashMap<String, VideoCheck>> {
    let mut out = std::collections::HashMap::new();
    for batch in ids.chunks(50) {
        let v: Value = http
            .get("https://www.googleapis.com/youtube/v3/videos")
            .query(&[
                ("part", "status"),
                ("id", &batch.join(",")),
                ("maxResults", "50"),
            ])
            .bearer_auth(token)
            .timeout(Duration::from_secs(30))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let items = v
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for id in batch {
            let check = match items
                .iter()
                .find(|i| i.get("id").and_then(Value::as_str) == Some(id))
            {
                Some(item) => video_check(item),
                None => VideoCheck::Gone("The video is no longer on YouTube.".into()),
            };
            out.insert(id.clone(), check);
        }
    }
    Ok(out)
}

/// Whether the signed-in channel may upload videos over 15 minutes (it must be verified).
pub async fn long_uploads_allowed(http: &Client, token: &str) -> anyhow::Result<bool> {
    let v: Value = http
        .get("https://www.googleapis.com/youtube/v3/channels?part=status&mine=true")
        .bearer_auth(token)
        .timeout(Duration::from_secs(30))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(v.pointer("/items/0/status/longUploadsStatus")
        .and_then(Value::as_str)
        == Some("allowed"))
}

/// The channel of each video the signed-in account can see (its own, and other channels'
/// public or unlisted videos). Private videos of another channel are left out.
pub async fn video_channels(
    http: &Client,
    token: &str,
    ids: &[String],
) -> anyhow::Result<std::collections::HashMap<String, String>> {
    let mut out = std::collections::HashMap::new();
    for batch in ids.chunks(50) {
        let v: Value = http
            .get("https://www.googleapis.com/youtube/v3/videos")
            .query(&[
                ("part", "snippet"),
                ("id", &batch.join(",")),
                ("maxResults", "50"),
            ])
            .bearer_auth(token)
            .timeout(Duration::from_secs(30))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        for item in v
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let (Some(id), Some(ch)) = (
                item.get("id").and_then(Value::as_str),
                item.pointer("/snippet/channelId").and_then(Value::as_str),
            ) {
                out.insert(id.to_string(), ch.to_string());
            }
        }
    }
    Ok(out)
}

/// The signed-in channel's id and title.
pub async fn my_channel(http: &Client, token: &str) -> anyhow::Result<(String, String)> {
    let v: Value = http
        .get("https://www.googleapis.com/youtube/v3/channels?part=snippet&mine=true")
        .bearer_auth(token)
        .timeout(Duration::from_secs(30))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let item = v.pointer("/items/0").ok_or_else(|| {
        anyhow::anyhow!(
            "this Google account has no YouTube channel yet; create one on youtube.com first"
        )
    })?;
    let id = item
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let title = item
        .pointer("/snippet/title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok((id, title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_header_gives_the_next_offset() {
        assert_eq!(next_offset(None), Some(0));
        assert_eq!(next_offset(Some("bytes=0-524287")), Some(524288));
        assert_eq!(next_offset(Some("garbage")), None);
    }

    #[test]
    fn errors_are_sorted_by_remedy() {
        let quota = r#"{"error":{"code":403,"message":"The request cannot be completed because you have exceeded your quota.","errors":[{"reason":"quotaExceeded"}]}}"#;
        assert!(
            matches!(classify(StatusCode::FORBIDDEN, quota), UploadError::Quota(m) if m.contains("quotaExceeded"))
        );
        let limit = r#"{"error":{"code":400,"message":"limit","errors":[{"reason":"uploadLimitExceeded"}]}}"#;
        assert!(matches!(
            classify(StatusCode::BAD_REQUEST, limit),
            UploadError::Quota(_)
        ));
        assert!(matches!(
            classify(StatusCode::UNAUTHORIZED, "{}"),
            UploadError::Auth(_)
        ));
        assert_eq!(
            classify(StatusCode::NOT_FOUND, ""),
            UploadError::SessionGone
        );
        assert!(matches!(
            classify(StatusCode::SERVICE_UNAVAILABLE, ""),
            UploadError::Retry(_)
        ));
        assert!(matches!(
            classify(StatusCode::TOO_MANY_REQUESTS, ""),
            UploadError::Retry(_)
        ));
        let bad = r#"{"error":{"code":400,"message":"Invalid title","errors":[{"reason":"invalidTitle"}]}}"#;
        assert_eq!(
            classify(StatusCode::BAD_REQUEST, bad),
            UploadError::Fatal("Invalid title (invalidTitle)".into())
        );
    }

    #[test]
    fn the_latest_uploads_are_read() {
        let v = json!({ "items": [
            { "snippet": { "title": "Jinx vs Ashe", "publishedAt": "1970-01-01T01:00:00Z", "resourceId": { "videoId": "abc" } } },
            { "snippet": { "title": "no id" } },
        ]});
        assert_eq!(listed(&v), [("abc".into(), "Jinx vs Ashe".into(), 3600)]);
        assert!(listed(&Value::Null).is_empty());
    }

    #[test]
    fn video_checks_read_youtubes_status() {
        let item = |v: Value| json!({ "id": "x", "status": v });
        assert_eq!(
            video_check(&item(json!({"uploadStatus": "uploaded"}))),
            VideoCheck::Pending
        );
        assert_eq!(
            video_check(&item(json!({"uploadStatus": "processed"}))),
            VideoCheck::Fine
        );
        match video_check(&item(
            json!({"uploadStatus": "rejected", "rejectionReason": "length"}),
        )) {
            VideoCheck::Gone(m) => {
                assert!(m.contains("15 minutes") && m.contains("youtube.com/verify"))
            }
            c => panic!("{c:?}"),
        }
        assert!(
            matches!(video_check(&item(json!({"uploadStatus": "failed", "failureReason": "codec"}))), VideoCheck::Gone(m) if m.contains("codec"))
        );
    }

    #[test]
    fn insert_body_privacy_is_checked() {
        let meta = VideoMeta {
            title: "t".into(),
            description: "d".into(),
            tags: vec!["League of Legends".into()],
        };
        assert_eq!(
            insert_body(&meta, "unlisted")["status"]["privacyStatus"],
            "unlisted"
        );
        assert_eq!(
            insert_body(&meta, "public")["status"]["privacyStatus"],
            "public"
        );
        assert_eq!(
            insert_body(&meta, "friends")["status"]["privacyStatus"],
            "private"
        );
        assert_eq!(insert_body(&meta, "private")["snippet"]["categoryId"], "20");
    }

    /// A one-request fake of YouTube's upload endpoint: checks the range, keeps the body.
    #[tokio::test]
    async fn streams_the_rest_of_the_file_in_one_request() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = std::env::temp_dir().join(format!("overseer-yt-put-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("game.mp4");
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&file, &data).unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut tmp = vec![0u8; 65536];
            let header_end = loop {
                let n = sock.read(&mut tmp).await.unwrap();
                buf.extend_from_slice(&tmp[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
            };
            let head = String::from_utf8_lossy(&buf[..header_end]).to_lowercase();
            let len: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            while buf.len() < header_end + len {
                let n = sock.read(&mut tmp).await.unwrap();
                buf.extend_from_slice(&tmp[..n]);
            }
            let body = r#"{"id":"vid42"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            (head, buf[header_end..].to_vec())
        });

        let sent = Arc::new(AtomicU64::new(0));
        let step = put_rest(
            &Client::new(),
            "tok",
            &format!("http://127.0.0.1:{port}/upload"),
            &file,
            1_000_000,
            data.len() as u64,
            sent.clone(),
        )
        .await
        .unwrap();
        assert_eq!(step, Step::Done("vid42".into()));
        let (head, body) = server.await.unwrap();
        assert!(
            head.contains("content-range: bytes 1000000-2999999/3000000"),
            "{head}"
        );
        assert_eq!(body, data[1_000_000..]);
        assert_eq!(sent.load(Ordering::Relaxed), 2_000_000);
        let _ = std::fs::remove_dir_all(dir);
    }
}
