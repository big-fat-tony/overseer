//! What has been queued and uploaded, kept in `youtube-uploads.json` in the app data folder,
//! so a recording is never uploaded twice and an interrupted upload resumes where it stopped.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

use super::retry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UploadState {
    /// Waiting its turn (or, with `retry_after`, waiting out a failure or the daily quota).
    Queued,
    /// The edited copy (cut, panels, thumbnail) is being made.
    Processing,
    Uploading,
    Done,
    /// Gave up; the user can retry.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadEntry {
    pub path: String,
    pub state: UploadState,
    /// "private", "unlisted" or "public", fixed when queued.
    pub privacy: String,
    pub size: u64,
    pub bytes_sent: u64,
    /// The resumable upload session; valid for about a week.
    #[serde(default)]
    pub session_uri: Option<String>,
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// Why the last attempt stopped.
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub attempts: u32,
    /// Unix seconds before which a queued entry is not tried again.
    #[serde(default)]
    pub retry_after: Option<i64>,
    /// Unix seconds.
    pub queued_at: i64,
    #[serde(default)]
    pub finished_at: Option<i64>,
    /// The YouTube channel the upload belongs to. None: queued while signed out, or uploaded
    /// before overseer kept track of channels (see [`UploadBook::legacy_ids`]).
    #[serde(default)]
    pub channel: Option<String>,
    /// The edited video being uploaded, once made: a copy beside the recording, or (with
    /// `in_place`) the recording itself after it was replaced.
    #[serde(default)]
    pub edit: Option<Edited>,
    /// YouTube has processed the video and kept it (see [`UploadBook::apply_checks`]).
    #[serde(default)]
    pub checked: bool,
    /// The game's finished review, for the description: added at upload, or written into the
    /// uploaded video's description when the review comes later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<super::metadata::ReviewNote>,
    /// Where the uploaded video's game clock reads 0:00, so the review's moments link into it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_start_s: Option<f64>,
    /// Of `bytes_sent`, what YouTube said it has.
    #[serde(default)]
    pub arrived: u64,
    /// When the upload session was opened, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_at: Option<i64>,
    /// The session is gone after (nearly) all was sent: the video may be on YouTube.
    #[serde(default)]
    pub unsure: bool,
    /// The video YouTube no longer showed: looked for once more before it goes up again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// The user wants it uploaded though the video is much shorter than the game.
    #[serde(default)]
    pub short_ok: bool,
}

/// An edited copy of a recording (see `edit.rs`) and how it maps onto the recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edited {
    pub file: String,
    /// Seconds cut off the start of the recording.
    pub cut: f64,
    /// Seconds into the recording at which the game clock reads 0:00, when known.
    pub game_start: Option<f64>,
    /// The thumbnail to set once the video is up.
    #[serde(default)]
    pub thumb: Option<String>,
    /// `file` is the recording itself, replaced by its edited version: never deleted, and
    /// never edited or shifted again.
    #[serde(default)]
    pub in_place: bool,
}

impl UploadEntry {
    pub fn url(&self) -> Option<String> {
        self.video_id.as_ref().map(|id| video_url(id))
    }

    /// Forget the upload session, but not that all of it may have got through.
    fn drop_session(&mut self) {
        let incomplete = self.arrived == self.bytes_sent && self.arrived < self.size;
        // the count is kept every 15 seconds: near the end is the end
        if self.session_uri.take().is_some() && !incomplete {
            self.unsure |= self.bytes_sent > 0 && self.bytes_sent >= self.size / 10 * 9;
        }
        self.bytes_sent = 0;
        self.arrived = 0;
    }
}

pub fn video_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

#[derive(Debug, Clone, PartialEq)]
pub enum Enqueued {
    Added,
    /// A failed upload queued again; it resumes its session when it still can.
    Requeued,
    AlreadyQueued,
    AlreadyUploaded(String),
}

/// The channel of an old upload YouTube does not show to the signed-in channel.
pub const OTHER_CHANNEL: &str = "other";

/// Paths compare without regard to case or slash direction, as on Windows.
pub fn same_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").to_lowercase();
    norm(a) == norm(b)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UploadBook {
    /// In queue order, for every channel.
    pub entries: Vec<UploadEntry>,
    /// The signed-in channel. Everything but [`UploadBook::set_channel`] and the legacy
    /// helpers sees only this channel's entries, so a recording uploaded to one channel is
    /// not "uploaded" on another.
    #[serde(skip)]
    pub channel: Option<String>,
}

impl UploadBook {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let mut book: Self = serde_json::from_slice(&bytes)
            .with_context(|| format!("parsing {}", path.display()))?;
        book.recover();
        Ok(book)
    }

    /// Written to a temporary file first, so a crash cannot leave half a file.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path).with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }

    /// An upload cut off by closing overseer is queued again; it resumes from its session.
    pub fn recover(&mut self) {
        for e in &mut self.entries {
            if matches!(e.state, UploadState::Uploading | UploadState::Processing) {
                e.state = UploadState::Queued;
            }
            // (older versions kept the video's address only in the message)
            if e.state == UploadState::Failed && e.was.is_none() {
                let m = e.message.as_deref().unwrap_or("");
                let id = m.split_once("(was https://www.youtube.com/watch?v=");
                e.was = id.map(|(_, id)| id.trim_end_matches(')').to_string());
            }
        }
    }

    fn is_mine(channel: &Option<String>, e: &UploadEntry) -> bool {
        // an old upload whose channel is not known yet still counts, until it is worked out
        e.channel == *channel || (e.channel.is_none() && e.state == UploadState::Done)
    }

    /// The signed-in channel's entries.
    pub fn mine(&self) -> impl Iterator<Item = &UploadEntry> {
        self.entries
            .iter()
            .filter(|e| Self::is_mine(&self.channel, e))
    }

    pub fn get(&self, path: &str) -> Option<&UploadEntry> {
        self.mine().find(|e| same_path(&e.path, path))
    }

    fn get_mut(&mut self, path: &str) -> Option<&mut UploadEntry> {
        let channel = self.channel.clone();
        self.entries
            .iter_mut()
            .find(|e| Self::is_mine(&channel, e) && same_path(&e.path, path))
    }

    /// Switch to the channel now signed in (None when signed out). Uploads queued while signed
    /// out go to the first channel signed in to; one with an upload session started under
    /// another sign-in starts over.
    pub fn set_channel(&mut self, channel: Option<String>) {
        if channel.is_some() {
            for e in self
                .entries
                .iter_mut()
                .filter(|e| e.channel.is_none() && e.state != UploadState::Done)
            {
                e.channel = channel.clone();
                e.drop_session();
            }
        }
        self.channel = channel;
    }

    /// Video ids of finished uploads whose channel is not known.
    pub fn legacy_ids(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.channel.is_none() && e.state == UploadState::Done)
            .filter_map(|e| e.video_id.clone())
            .collect()
    }

    /// Settle the channel of old uploads: `owners` maps the video ids YouTube showed to their
    /// channel; a video it did not show is on another channel (or deleted).
    pub fn assign_legacy(&mut self, owners: &std::collections::HashMap<String, String>) -> usize {
        let mut n = 0;
        for e in self
            .entries
            .iter_mut()
            .filter(|e| e.channel.is_none() && e.state == UploadState::Done)
        {
            let owner = e.video_id.as_ref().and_then(|id| owners.get(id)).cloned();
            e.channel = Some(owner.unwrap_or_else(|| OTHER_CHANNEL.to_string()));
            n += 1;
        }
        n
    }

    pub fn enqueue(&mut self, path: &str, size: u64, privacy: &str, now: i64) -> Enqueued {
        if let Some(e) = self.get_mut(path) {
            return match e.state {
                UploadState::Done => Enqueued::AlreadyUploaded(e.url().unwrap_or_default()),
                UploadState::Queued | UploadState::Processing | UploadState::Uploading => {
                    Enqueued::AlreadyQueued
                }
                UploadState::Failed => {
                    e.state = UploadState::Queued;
                    e.attempts = 0;
                    e.retry_after = None;
                    if e.size != size && e.edit.is_none() {
                        // the file changed: its old session cannot be resumed
                        e.drop_session();
                        e.size = size;
                    }
                    Enqueued::Requeued
                }
            };
        }
        self.entries.push(UploadEntry {
            path: path.to_string(),
            state: UploadState::Queued,
            privacy: privacy.to_string(),
            size,
            bytes_sent: 0,
            session_uri: None,
            video_id: None,
            title: None,
            message: None,
            attempts: 0,
            retry_after: None,
            queued_at: now,
            finished_at: None,
            channel: self.channel.clone(),
            edit: None,
            checked: false,
            review: None,
            game_start_s: None,
            arrived: 0,
            opened_at: None,
            unsure: false,
            was: None,
            short_ok: false,
        });
        Enqueued::Added
    }

    /// The first queued upload whose wait is over.
    pub fn next_ready(&self, now: i64) -> Option<&UploadEntry> {
        self.mine()
            .find(|e| e.state == UploadState::Queued && e.retry_after.is_none_or(|t| t <= now))
    }

    /// The next to upload after `except` (the one uploading now).
    pub fn next_ready_except(&self, now: i64, except: &str) -> Option<&UploadEntry> {
        self.mine().find(|e| {
            e.state == UploadState::Queued
                && e.retry_after.is_none_or(|t| t <= now)
                && !same_path(&e.path, except)
        })
    }

    /// Its edit was made ahead of time; it waits for the upload before it.
    pub fn prepared(&mut self, path: &str) {
        if let Some(e) = self.get_mut(path) {
            if e.state == UploadState::Processing {
                e.state = UploadState::Queued;
                e.message = Some("Edited; uploads next".into());
            }
        }
    }

    /// The edited copy is being made; `start` follows once it is.
    pub fn processing(&mut self, path: &str) {
        if let Some(e) = self.get_mut(path) {
            e.state = UploadState::Processing;
            e.message = None;
        }
    }

    pub fn start(&mut self, path: &str, title: &str) {
        if let Some(e) = self.get_mut(path) {
            e.state = UploadState::Uploading;
            e.title = Some(title.to_string());
            e.message = None;
        }
    }

    pub fn set_edit(&mut self, path: &str, edit: Option<Edited>) {
        if let Some(e) = self.get_mut(path) {
            e.edit = edit;
        }
    }

    pub fn open_session(&mut self, path: &str, uri: String, now: i64) {
        if let Some(e) = self.get_mut(path) {
            e.session_uri = Some(uri);
            e.opened_at = Some(now);
            e.bytes_sent = 0;
            e.arrived = 0;
        }
    }

    pub fn drop_session(&mut self, path: &str) {
        if let Some(e) = self.get_mut(path) {
            e.drop_session();
        }
    }

    /// So much was sent; what of it arrived is not known yet.
    pub fn progress(&mut self, path: &str, sent: u64) {
        if let Some(e) = self.get_mut(path) {
            e.bytes_sent = sent.min(e.size);
        }
    }

    /// YouTube says it has so much.
    pub fn arrived(&mut self, path: &str, offset: u64) {
        if let Some(e) = self.get_mut(path) {
            let offset = offset.min(e.size);
            if offset > e.arrived {
                // data got through, so earlier failures no longer count
                e.attempts = 0;
            }
            e.arrived = offset;
            e.bytes_sent = offset;
        }
    }

    /// Every uploaded video of this channel, confirmed or not: a confirmed video can still be
    /// deleted later, in YouTube Studio.
    pub fn uploaded_ids(&self) -> Vec<String> {
        self.mine()
            .filter(|e| e.state == UploadState::Done)
            .filter_map(|e| e.video_id.clone())
            .collect()
    }

    /// Uploaded videos of this channel whose fate on YouTube is not known yet.
    pub fn unchecked_ids(&self) -> Vec<String> {
        self.mine()
            .filter(|e| e.state == UploadState::Done && !e.checked)
            .filter_map(|e| e.video_id.clone())
            .collect()
    }

    /// Record what YouTube made of uploaded videos. A removed or rejected video's upload fails,
    /// so Retry uploads it again. Returns how many failed.
    pub fn apply_checks(
        &mut self,
        checks: &std::collections::HashMap<String, super::upload::VideoCheck>,
    ) -> usize {
        use super::upload::VideoCheck;
        let channel = self.channel.clone();
        let mut gone = 0;
        for e in self
            .entries
            .iter_mut()
            .filter(|e| Self::is_mine(&channel, e) && e.state == UploadState::Done)
        {
            match e.video_id.as_ref().and_then(|id| checks.get(id)) {
                Some(VideoCheck::Fine) => e.checked = true,
                Some(VideoCheck::Gone(why)) => {
                    e.state = UploadState::Failed;
                    e.message = Some(format!(
                        "{why} (was {})",
                        e.video_id.as_deref().map(video_url).unwrap_or_default()
                    ));
                    e.was = e.video_id.take();
                    e.bytes_sent = 0;
                    e.session_uri = None;
                    e.finished_at = None;
                    e.attempts = 0;
                    gone += 1;
                }
                Some(VideoCheck::Pending) | None => {}
            }
        }
        gone
    }

    /// The earlier video is no longer on YouTube, asked once more.
    pub fn really_gone(&mut self, path: &str) {
        if let Some(e) = self.get_mut(path) {
            e.was = None;
        }
    }

    pub fn done(&mut self, path: &str, video_id: &str, now: i64) {
        if let Some(e) = self.get_mut(path) {
            e.state = UploadState::Done;
            e.checked = false;
            e.video_id = Some(video_id.to_string());
            e.bytes_sent = e.size;
            e.session_uri = None;
            e.unsure = false;
            e.was = None;
            e.message = None;
            e.retry_after = None;
            e.finished_at = Some(now);
        }
    }

    /// A failure: tried again after a while if it may pass by itself (see [`retry::pause`]),
    /// else it waits for the user.
    pub fn retry_later(&mut self, path: &str, message: &str, now: i64) {
        if let Some(e) = self.get_mut(path) {
            e.attempts += 1;
            e.message = Some(message.to_string());
            let wait = retry::pause(retry::reason(message), e.attempts);
            e.retry_after = wait.map(|s| now + s);
            e.state = match wait {
                Some(_) => UploadState::Queued,
                None => UploadState::Failed,
            };
        }
    }

    /// Wait without counting an attempt (the daily quota, or a game being played).
    pub fn defer(&mut self, path: &str, message: &str, until: i64) {
        if let Some(e) = self.get_mut(path) {
            e.state = UploadState::Queued;
            e.message = Some(message.to_string());
            e.retry_after = Some(until);
        }
    }

    /// A failure retrying cannot fix.
    pub fn fail(&mut self, path: &str, message: &str) {
        if let Some(e) = self.get_mut(path) {
            e.state = UploadState::Failed;
            e.message = Some(message.to_string());
            e.retry_after = None;
        }
    }

    /// Upload a finished video again, as a new video (the old one stays on YouTube until the
    /// user deletes it). `privacy` is the current setting.
    pub fn reupload(&mut self, path: &str, privacy: &str) -> bool {
        match self.get_mut(path) {
            Some(e) if e.state == UploadState::Done => {
                let old = e.url();
                e.state = UploadState::Queued;
                e.privacy = privacy.to_string();
                e.video_id = None;
                e.bytes_sent = 0;
                e.session_uri = None;
                e.finished_at = None;
                e.attempts = 0;
                e.retry_after = None;
                e.checked = false;
                e.edit = None;
                e.title = None;
                e.message = old.map(|u| {
                    format!("Uploading again; delete the old video in YouTube Studio: {u}")
                });
                true
            }
            _ => false,
        }
    }

    /// Every failed upload back to the queue (see [`retry::in_all`]). Returns how many.
    pub fn retry_all(&mut self) -> usize {
        let failed = self.mine().filter(|e| retry::in_all(e));
        let paths: Vec<String> = failed.map(|e| e.path.clone()).collect();
        paths.iter().filter(|p| self.retry(p, false)).count()
    }

    /// Back to the queue, now. `anyway`: the user's yes to what the row asked.
    pub fn retry(&mut self, path: &str, anyway: bool) -> bool {
        match self.get_mut(path) {
            Some(e) if matches!(e.state, UploadState::Failed | UploadState::Queued) => {
                if anyway && e.message.as_deref() == Some(retry::UNSURE) {
                    e.unsure = false;
                } else if anyway {
                    e.short_ok = true;
                }
                e.state = UploadState::Queued;
                e.attempts = 0;
                e.retry_after = None;
                true
            }
            _ => false,
        }
    }

    /// Start again now every waiting or failed upload that stopped on Riot's API (a missing,
    /// expired or rejected key, Riot's errors), as after a new key is saved. Returns how many.
    pub fn retry_riot(&mut self) -> usize {
        let channel = self.channel.clone();
        let mut n = 0;
        for e in self.entries.iter_mut().filter(|e| {
            Self::is_mine(&channel, e)
                && matches!(e.state, UploadState::Queued | UploadState::Failed)
                && e.message.as_deref().is_some_and(is_riot_message)
        }) {
            e.state = UploadState::Queued;
            e.attempts = 0;
            e.retry_after = None;
            n += 1;
        }
        n
    }

    /// Take a queued or failed upload off the queue. Uploaded and uploading entries stay.
    pub fn remove(&mut self, path: &str) -> bool {
        let before = self.entries.len();
        let channel = self.channel.clone();
        self.entries.retain(|e| {
            !(Self::is_mine(&channel, e)
                && same_path(&e.path, path)
                && matches!(e.state, UploadState::Queued | UploadState::Failed))
        });
        self.entries.len() != before
    }
}

/// When YouTube's daily quota resets: midnight Pacific time, taken as 08:00 UTC
/// (an hour late in summer, which only means waiting a little longer).
pub fn next_quota_reset(now: i64) -> i64 {
    let day = 86_400;
    let reset_in_day = 8 * 3600;
    let today_reset = now - now.rem_euclid(day) + reset_in_day;
    if today_reset > now {
        today_reset
    } else {
        today_reset + day
    }
}

/// Whether a wait or failure came from Riot's API: every such message names Riot.
pub fn is_riot_message(m: &str) -> bool {
    m.contains("Riot")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_upload_is_edited_while_one_uploads() {
        let mut b = UploadBook::default();
        b.enqueue("a.mp4", 10, "private", 1);
        b.enqueue("b.mp4", 10, "private", 2);
        b.start("a.mp4", "A");
        assert_eq!(b.next_ready_except(3, "a.mp4").unwrap().path, "b.mp4");
        b.processing("b.mp4");
        assert!(b.next_ready_except(3, "a.mp4").is_none(), "not twice");
        b.prepared("b.mp4");
        let e = b.get("b.mp4").unwrap();
        assert_eq!(e.state, UploadState::Queued);
        b.done("a.mp4", "id", 4);
        assert_eq!(b.next_ready(5).unwrap().path, "b.mp4");
        b.defer("b.mp4", "Waiting for the game's LP change", 100);
        b.prepared("b.mp4");
        assert_eq!(
            b.get("b.mp4").unwrap().retry_after,
            Some(100),
            "a wait stays"
        );
    }

    #[test]
    fn a_new_riot_key_retries_what_riot_stopped() {
        let mut b = UploadBook::default();
        for (p, t) in [("a.mp4", 1), ("b.mp4", 2), ("c.mp4", 3), ("d.mp4", 4)] {
            b.enqueue(p, 10, "private", t);
        }
        b.defer(
            "a.mp4",
            "Riot did not accept the API key; paste a fresh one",
            1000,
        );
        for _ in 0..retry::MAX_AUTO_ATTEMPTS {
            b.retry_later("b.mp4", "editing the video: Riot's API answered 503", 5);
        }
        assert_eq!(b.get("b.mp4").unwrap().state, UploadState::Failed);
        b.defer("c.mp4", "YouTube's daily upload limit is used up", 1000);
        assert_eq!(b.retry_riot(), 2);
        for p in ["a.mp4", "b.mp4"] {
            let e = b.get(p).unwrap();
            assert_eq!(
                (e.state, e.retry_after, e.attempts),
                (UploadState::Queued, None, 0)
            );
        }
        assert_eq!(
            b.get("c.mp4").unwrap().retry_after,
            Some(1000),
            "YouTube's wait stays"
        );
        assert_eq!(b.retry_riot(), 2, "still marked until they run again");
    }

    const P: &str = "C:\\Rec\\2026-12-14_20-31 Jinx.mp4";

    #[test]
    fn nothing_uploads_twice() {
        let mut b = UploadBook::default();
        assert_eq!(b.enqueue(P, 100, "private", 1), Enqueued::Added);
        assert_eq!(b.enqueue(P, 100, "private", 2), Enqueued::AlreadyQueued);
        b.start(P, "Jinx");
        b.done(P, "abc123", 3);
        assert_eq!(
            b.enqueue("c:/rec/2026-12-14_20-31 JINX.mp4", 100, "unlisted", 4),
            Enqueued::AlreadyUploaded("https://www.youtube.com/watch?v=abc123".into())
        );
        assert_eq!(b.entries.len(), 1);
        assert!(b.next_ready(5).is_none());
        assert!(!b.remove(P), "an uploaded entry is kept");
    }

    #[test]
    fn an_upload_belongs_to_its_channel() {
        let mut b = UploadBook::default();
        b.set_channel(Some("UC_old".into()));
        b.enqueue(P, 100, "private", 1);
        b.done(P, "abc123", 2);
        assert_eq!(b.entries[0].channel.as_deref(), Some("UC_old"));

        b.set_channel(Some("UC_new".into()));
        assert!(b.get(P).is_none(), "not uploaded on the new channel");
        assert_eq!(b.mine().count(), 0);
        assert_eq!(b.enqueue(P, 100, "private", 3), Enqueued::Added);
        assert_eq!(b.next_ready(4).unwrap().channel.as_deref(), Some("UC_new"));
        assert_eq!(b.entries.len(), 2);

        b.set_channel(Some("UC_old".into()));
        assert!(matches!(
            b.enqueue(P, 100, "private", 5),
            Enqueued::AlreadyUploaded(_)
        ));
        assert!(
            b.next_ready(6).is_none(),
            "the other channel's queue is not this one's"
        );
    }

    #[test]
    fn queued_while_signed_out_goes_to_the_next_channel() {
        let mut b = UploadBook::default();
        b.enqueue("a.mp4", 10, "private", 1);
        b.open_session("a.mp4", "https://upload/session".into(), 1);
        b.progress("a.mp4", 4);
        b.set_channel(Some("UC_new".into()));
        let e = b.get("a.mp4").unwrap();
        assert_eq!(e.channel.as_deref(), Some("UC_new"));
        assert_eq!(
            (e.session_uri.clone(), e.bytes_sent),
            (None, 0),
            "a session of an unknown sign-in starts over"
        );
    }

    #[test]
    fn old_uploads_get_their_channel_from_youtube() {
        let mut b = UploadBook::default();
        for (p, id) in [("a.mp4", "vid_a"), ("b.mp4", "vid_b")] {
            b.enqueue(p, 1, "private", 1);
            b.done(p, id, 2);
        }
        b.set_channel(Some("UC_new".into()));
        assert_eq!(
            b.legacy_ids(),
            vec!["vid_a".to_string(), "vid_b".to_string()]
        );
        assert_eq!(b.mine().count(), 2, "counted until worked out");
        let owners = [("vid_b".to_string(), "UC_new".to_string())]
            .into_iter()
            .collect();
        assert_eq!(b.assign_legacy(&owners), 2);
        assert!(
            b.get("a.mp4").is_none(),
            "not visible to this channel: another channel's"
        );
        assert_eq!(b.get("b.mp4").unwrap().channel.as_deref(), Some("UC_new"));
        assert_eq!(b.entries[0].channel.as_deref(), Some(OTHER_CHANNEL));
        assert!(b.legacy_ids().is_empty());
    }

    #[test]
    fn a_video_youtube_removed_fails_and_can_be_retried() {
        use super::super::upload::VideoCheck;
        let mut b = UploadBook::default();
        b.enqueue(P, 10, "public", 1);
        b.done(P, "vid", 2);
        b.enqueue("c:/rec/b.mp4", 10, "public", 1);
        b.done("c:/rec/b.mp4", "ok", 2);
        assert_eq!(b.unchecked_ids(), vec!["vid".to_string(), "ok".to_string()]);

        let mut checks = std::collections::HashMap::new();
        checks.insert("vid".to_string(), VideoCheck::Pending);
        checks.insert("ok".to_string(), VideoCheck::Fine);
        assert_eq!(b.apply_checks(&checks), 0);
        assert_eq!(
            b.unchecked_ids(),
            vec!["vid".to_string()],
            "processing: ask again later"
        );

        checks.insert("vid".to_string(), VideoCheck::Gone("too long".into()));
        assert_eq!(b.apply_checks(&checks), 1);
        let e = b.get(P).unwrap();
        assert_eq!(
            (e.state, e.video_id.as_deref(), e.bytes_sent),
            (UploadState::Failed, None, 0)
        );
        assert!(e.message.as_deref().unwrap().starts_with("too long"));
        assert!(b.unchecked_ids().is_empty());

        assert_eq!(b.retry_all(), 0, "not with all: YouTube took it off");
        assert!(b.retry(P, false));
        assert_eq!(b.next_ready(3).map(|e| e.path.as_str()), Some(P));
    }

    #[test]
    fn an_uploaded_video_can_be_uploaded_again() {
        let mut b = UploadBook::default();
        b.enqueue(P, 10, "private", 1);
        b.done(P, "old", 2);
        assert!(b.reupload(P, "public"));
        let e = b.get(P).unwrap();
        assert_eq!(
            (
                e.state,
                e.privacy.as_str(),
                e.video_id.as_deref(),
                e.bytes_sent
            ),
            (UploadState::Queued, "public", None, 0)
        );
        assert!(e.message.as_deref().unwrap().contains("watch?v=old"));
        assert_eq!(b.next_ready(3).map(|e| e.path.as_str()), Some(P));
        assert!(!b.reupload(P, "public"), "only finished uploads");
    }

    #[test]
    fn processing_is_neither_ready_nor_lost() {
        let mut b = UploadBook::default();
        b.enqueue(P, 1, "public", 1);
        b.processing(P);
        assert_eq!(b.get(P).unwrap().state, UploadState::Processing);
        assert!(b.next_ready(2).is_none(), "not picked up twice");
        assert_eq!(b.enqueue(P, 1, "public", 3), Enqueued::AlreadyQueued);
        b.recover();
        assert_eq!(
            b.get(P).unwrap().state,
            UploadState::Queued,
            "an edit cut off by closing overseer starts again"
        );
        b.processing(P);
        b.defer(P, "waiting for a Riot key", 100);
        assert_eq!(b.get(P).unwrap().state, UploadState::Queued);
    }

    #[test]
    fn queue_runs_in_order_and_skips_waiting_entries() {
        let mut b = UploadBook::default();
        b.enqueue("a.mp4", 1, "private", 1);
        b.enqueue("b.mp4", 1, "private", 2);
        assert_eq!(b.next_ready(10).unwrap().path, "a.mp4");
        b.defer("a.mp4", "quota", 100);
        assert_eq!(b.next_ready(10).unwrap().path, "b.mp4");
        assert_eq!(b.next_ready(100).unwrap().path, "a.mp4");
    }

    #[test]
    fn failures_back_off_then_give_up_and_can_be_retried() {
        let mut b = UploadBook::default();
        b.enqueue(P, 10, "private", 0);
        b.retry_later(P, "HTTP 503", 1000);
        assert_eq!(b.get(P).unwrap().retry_after, Some(1060));
        b.retry_later(P, "HTTP 503", 1000);
        assert_eq!(b.get(P).unwrap().retry_after, Some(1120));
        for _ in 2..retry::MAX_AUTO_ATTEMPTS {
            b.retry_later(P, "HTTP 503", 1000);
        }
        let e = b.get(P).unwrap();
        assert_eq!(e.state, UploadState::Failed);
        assert_eq!(e.message.as_deref(), Some("HTTP 503"));
        assert!(b.next_ready(i64::MAX).is_none());

        assert!(b.retry(P, false));
        let e = b.get(P).unwrap();
        assert_eq!(
            (e.state, e.attempts, e.retry_after),
            (UploadState::Queued, 0, None)
        );
    }

    #[test]
    fn only_new_data_resets_the_attempt_count() {
        let mut b = UploadBook::default();
        b.enqueue(P, 10, "private", 0);
        b.retry_later(P, "network: timeout", 0);
        b.progress(P, 5);
        b.arrived(P, 0);
        assert_eq!(
            b.get(P).unwrap().attempts,
            1,
            "no new data: the failure still counts"
        );
        b.arrived(P, 50);
        let e = b.get(P).unwrap();
        assert_eq!((e.attempts, e.bytes_sent), (0, 10));
    }

    #[test]
    fn failed_upload_requeues_and_keeps_its_session_unless_the_file_changed() {
        let mut b = UploadBook::default();
        b.enqueue(P, 10, "private", 0);
        b.open_session(P, "https://upload/session".into(), 1);
        b.progress(P, 4);
        b.fail(P, "bad request");
        assert_eq!(b.enqueue(P, 10, "private", 1), Enqueued::Requeued);
        assert_eq!(
            b.get(P).unwrap().session_uri.as_deref(),
            Some("https://upload/session")
        );
        b.fail(P, "bad request");
        b.enqueue(P, 20, "private", 2);
        let e = b.get(P).unwrap();
        assert_eq!(
            (e.session_uri.as_deref(), e.bytes_sent, e.size),
            (None, 0, 20)
        );
    }

    #[test]
    fn interrupted_uploads_resume_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("overseer-yt-test-{}", std::process::id()));
        let file = dir.join("youtube-uploads.json");
        let mut b = UploadBook::default();
        b.enqueue(P, 10, "unlisted", 0);
        b.start(P, "Jinx");
        b.open_session(P, "https://upload/session".into(), 1);
        b.save(&file).unwrap();

        let loaded = UploadBook::load(&file).unwrap();
        let e = loaded.get(P).unwrap();
        assert_eq!(e.state, UploadState::Queued);
        assert_eq!(e.session_uri.as_deref(), Some("https://upload/session"));
        assert_eq!(e.privacy, "unlisted");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_upload_that_may_be_there_is_not_forgotten() {
        let unsure = |sent: u64, arrived: Option<u64>| {
            let mut b = UploadBook::default();
            b.enqueue(P, 100, "private", 0);
            b.open_session(P, "https://upload/session".into(), 1);
            b.progress(P, sent);
            if let Some(n) = arrived {
                b.arrived(P, n);
            }
            b.drop_session(P);
            assert_eq!(b.get(P).unwrap().bytes_sent, 0);
            b.get(P).unwrap().unsure
        };
        assert!(unsure(100, None) && unsure(95, None));
        assert!(!unsure(50, None), "half of it is no video");
        assert!(!unsure(100, Some(95)), "YouTube says it lacks the end");
        assert!(unsure(100, Some(100)));

        let mut b = UploadBook::default();
        b.enqueue(P, 100, "private", 0);
        b.entries[0].unsure = true;
        b.fail(P, retry::UNSURE);
        assert_eq!(b.retry_all(), 0, "the user decides");
        assert!(b.retry(P, false) && b.get(P).unwrap().unsure);
        assert!(b.retry(P, true) && !b.get(P).unwrap().unsure);
    }

    #[test]
    fn failures_of_an_older_version_can_be_retried() {
        let old = |path: &str, message: &str| {
            format!(
                r#"{{"path":"{path}","state":"failed","privacy":"unlisted","size":10,"bytesSent":0,"message":{message},"queuedAt":1}}"#
            )
        };
        let text = [
            old("a.mp4", "null"),
            old("b.mp4", r#""editing the video: no space left""#),
            old(
                "c.mp4",
                r#""gone (was https://www.youtube.com/watch?v=vid42)""#,
            ),
        ]
        .join(",");
        let mut b: UploadBook =
            serde_json::from_str(&format!(r#"{{"entries":[{text}]}}"#)).unwrap();
        b.recover();
        assert_eq!(b.get("c.mp4").unwrap().was.as_deref(), Some("vid42"));
        assert_eq!(b.retry_all(), 2);
        let e = b.next_ready(2).unwrap();
        assert_eq!((e.path.as_str(), e.privacy.as_str()), ("a.mp4", "unlisted"));
    }

    #[test]
    fn missing_book_is_empty() {
        let b = UploadBook::load(Path::new("Z:\\does\\not\\exist.json")).unwrap();
        assert!(b.entries.is_empty());
    }

    #[test]
    fn quota_resets_at_eight_utc() {
        let day = 86_400;
        assert_eq!(next_quota_reset(0), 8 * 3600);
        assert_eq!(next_quota_reset(8 * 3600), day + 8 * 3600);
        assert_eq!(next_quota_reset(day + 9 * 3600), 2 * day + 8 * 3600);
    }
}
