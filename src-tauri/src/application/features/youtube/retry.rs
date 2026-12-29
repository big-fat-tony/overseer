//! After an upload failed: why, in plain words, whether it is tried again without being asked,
//! and what the video list says about it. The reason is read from the message in the upload
//! book, so games that failed under an older version have one too.

use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path};

use super::uploads::{UploadEntry, UploadState};
use crate::adapters::outbound::drive_room;

/// YouTube got everything but gave no answer, and the video is not in the channel's list.
pub const UNSURE: &str =
    "All of it was sent, but YouTube gave no answer. It may be on your channel already: look in YouTube Studio.";
const SHORT: &str = "minutes were recorded.";

/// The question a stopped upload asks, which only the user can answer.
pub fn question(message: &str) -> Option<&'static str> {
    if message == UNSURE {
        Some("Upload it again? If it is there, you have it twice.")
    } else if message.ends_with(SHORT) {
        Some("Upload anyway?")
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    DiskFull,
    SignedOut,
    DailyLimit,
    Network,
    Server,
    Missing,
    Broken,
    NoFfmpeg,
    Unknown,
}

/// What a message of ours, YouTube's, Riot's, ffmpeg's or the system's is about.
pub fn reason(message: &str) -> Reason {
    use Reason::*;
    let m = message.to_lowercase();
    // in this order: ffmpeg that can't be started is "not found" as well. The numbers are
    // Windows' own, whose words are in the user's language
    let table: [(Reason, &[&str]); 8] = [
        (NoFfmpeg, &["could not start"]),
        (
            DiskFull,
            &[
                "no space left",
                "not enough room",
                "not enough space",
                "os error 112)",
                "os error 39)",
            ],
        ),
        (
            DailyLimit,
            &[
                "daily upload limit",
                "quotaexceeded",
                "dailylimitexceeded",
                "uploadlimitexceeded",
            ],
        ),
        (
            Server,
            &[
                "answered 5",
                "answered 429",
                "rate limit",
                "http 5",
                "http 429",
                "server error",
                "backenderror",
                "did not finish",
                "opened no upload session",
                "session expired",
            ],
        ),
        (
            SignedOut,
            &[
                "sign in",
                "signed in",
                "autherror",
                "invalid credentials",
                "client secret is missing",
                "refused the token request",
            ],
        ),
        (
            Broken,
            &["moov atom not found", "invalid data found", "no index"],
        ),
        (
            Missing,
            &["cannot read", "os error 2)", "os error 3)", "no such file"],
        ),
        (
            Network,
            &[
                "network:",
                "contacting google",
                "stalled",
                "reaching riot",
                "reading riot",
                "error sending request",
                "timed out",
            ],
        ),
    ];
    (table.iter())
        .find(|(_, words)| words.iter().any(|w| m.contains(w)))
        .map_or(Unknown, |(r, _)| *r)
}

/// Only what passes by itself is tried again by itself.
pub fn by_itself(r: Reason) -> bool {
    matches!(r, Reason::Network | Reason::Server)
}

/// Failures in a row after which an upload stops retrying by itself: after an hour and a half.
pub const MAX_AUTO_ATTEMPTS: u32 = 8;

/// Seconds to the next try after so many failures in a row: 1, 2, 4… minutes, at most 30.
/// None: it waits for the user.
pub fn pause(r: Reason, failures: u32) -> Option<i64> {
    (by_itself(r) && failures < MAX_AUTO_ATTEMPTS)
        .then(|| (60i64 << failures.saturating_sub(1).min(10)).min(30 * 60))
}

fn words(r: Reason) -> &'static str {
    match r {
        Reason::DiskFull => "The drive with your recordings is full. Free some space first.",
        Reason::SignedOut => "You are signed out of YouTube. Sign in on the YouTube page.",
        Reason::DailyLimit => "YouTube's daily limit is used up.",
        Reason::Network => "YouTube or Riot could not be reached: no network?",
        Reason::Server => "The server had a problem.",
        Reason::Missing => "The video file is missing or can't be read.",
        Reason::Broken => {
            "The video file was broken, so it was not uploaded. Retry looks at it again."
        }
        Reason::NoFfmpeg => "ffmpeg was not found on this computer.",
        Reason::Unknown => "Unknown reason",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Failed,
    /// The user decides.
    Asks,
    Waiting,
    Working,
}

/// What a video's row says about its upload.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub path: String,
    pub kind: Kind,
    pub label: String,
    pub why: String,
    pub question: Option<&'static str>,
    /// "Retry all failed" takes it too.
    pub all: bool,
}

/// Uploads, and the copies made for them, wait while a game is played and until its recording
/// is saved. The "while playing" setting lets them run.
pub fn waits(recording: bool, in_game: bool, while_playing: bool) -> bool {
    (recording || in_game) && !while_playing
}

/// What the uploader is doing.
#[derive(Debug, Clone, Default)]
pub struct Uploader {
    pub now: i64,
    pub running: bool,
    pub signed_in: bool,
    /// A game runs, and uploads wait for it.
    pub game: bool,
    /// (path, stage before the upload, percent sent)
    pub at_work: Vec<(String, Option<String>, u64)>,
}

/// "Retry all failed" leaves out what the user must decide, what was taken off YouTube, and what
/// is no longer on this computer.
pub fn in_all(e: &UploadEntry) -> bool {
    e.state == UploadState::Failed
        && !e.unsure
        && question(e.message.as_deref().unwrap_or("")).is_none()
        && e.was.is_none()
        && reason(e.message.as_deref().unwrap_or("")) != Reason::Missing
}

/// None: uploaded.
pub fn note(e: &UploadEntry, u: &Uploader) -> Option<Note> {
    let message = e.message.as_deref().unwrap_or("");
    let r = reason(message);
    let (kind, label, why) = match e.state {
        UploadState::Done => return None,
        UploadState::Failed if question(message).is_some() => {
            (Kind::Asks, "Upload anyway?".into(), message.into())
        }
        UploadState::Failed if e.was.is_some() => {
            (Kind::Failed, "Not on YouTube, retry".into(), message.into())
        }
        UploadState::Failed => {
            let why = match (r, message) {
                (Reason::Unknown, "") => format!("{}.", words(r)),
                (Reason::Unknown, m) => format!("{}: {m}", words(r)),
                _ => words(r).into(),
            };
            (Kind::Failed, "Upload failed, retry".into(), why)
        }
        UploadState::Processing | UploadState::Uploading => {
            let at = u.at_work.iter().find(|(p, ..)| *p == e.path);
            let (label, why) = match at {
                Some((_, Some(stage), _)) => ("Preparing".into(), stage.clone()),
                Some((_, None, percent)) => (format!("Uploading {percent}%"), String::new()),
                None => ("Uploading".into(), String::new()),
            };
            (Kind::Working, label, why)
        }
        UploadState::Queued => {
            let why = if !u.running {
                "YouTube Uploads is turned off in Features.".into()
            } else if !u.signed_in {
                words(Reason::SignedOut).into()
            } else if u.game {
                "Goes on after the game.".into()
            } else {
                match e.retry_after.filter(|t| *t > u.now) {
                    Some(t) if by_itself(r) => format!("{} Next try at {}.", words(r), clock(t)),
                    Some(_) => message.into(),
                    None => "Next in line.".into(),
                }
            };
            (Kind::Waiting, "Waiting".into(), why)
        }
    };
    Some(Note {
        path: e.path.clone(),
        kind,
        label,
        why,
        question: question(message).filter(|_| kind == Kind::Asks),
        all: in_all(e),
    })
}

fn clock(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

/// A video of the channel's list: id, title, when it was uploaded (Unix seconds).
pub type Listed = (String, String, i64);

/// The video an upload became, if YouTube got it: the same title, uploaded since the upload
/// began (the two clocks may differ a little).
pub fn same_video(list: &[Listed], title: &str, since: i64) -> Option<String> {
    list.iter()
        .find(|(_, t, at)| t == title && *at >= since - 300)
        .map(|(id, ..)| id.clone())
}

/// Bytes an edited copy needs on the drive while it is made: the pieces and the copy itself,
/// and some to spare.
pub fn room_needed(size: u64) -> u64 {
    drive_room::for_copy(2 * size)
}

/// None: enough room on `src`'s drive for its edited copy, or not known. Else what is missing.
pub fn lacks_room(src: &Path) -> Option<String> {
    let need = room_needed(std::fs::metadata(src).ok()?.len());
    let drive = match src.components().next() {
        Some(Component::Prefix(p)) => p.as_os_str().to_string_lossy().into_owned(),
        _ => "the drive".into(),
    };
    drive_room::lacks(src, need).map(|why| no_room(&drive, &why))
}

fn no_room(drive: &str, why: &str) -> String {
    let drive = drive.trim_end_matches(':');
    format!("Not enough room on {drive}: {why}. Goes on by itself when there is room.")
}

/// A video much shorter than its game: the question to ask before it is uploaded.
pub fn too_short(video_s: f64, game_s: f64) -> Option<String> {
    (video_s > 0.0 && video_s < 0.7 * game_s && game_s - video_s > 120.0).then(|| {
        let minutes = |s: f64| (s / 60.0).round();
        format!("Only {} of {} {SHORT}", minutes(video_s), minutes(game_s))
    })
}

/// Whether an MP4 was finished: it has its index (moov) and its picture (mdat), both whole. One
/// written in fragments (moof) plays without its end.
pub fn playable(f: &mut (impl Read + Seek)) -> std::io::Result<bool> {
    let len = f.seek(SeekFrom::End(0))?;
    let (mut at, mut index, mut picture) = (0, false, false);
    while at + 16 <= len {
        let mut head = [0; 16];
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut head)?;
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            0 => len - at,
            1 => u64::from_be_bytes(head[8..].try_into().unwrap_or_default()),
            n => n as u64,
        };
        let whole = size >= 8 && size <= len - at;
        match &head[4..8] {
            b"moof" if index => return Ok(true),
            b"moov" => index |= whole,
            b"mdat" => picture |= whole,
            _ => {}
        }
        if !whole {
            break;
        }
        at += size;
    }
    Ok(index && picture)
}

/// At most so many bytes of log are kept.
const LOG_BYTES: usize = 100_000;

/// One line in the uploads' own small log: when, which recording (by its date), what and why.
pub fn log(file: &Path, recording: &Path, attempt: u32, what: &str, why: &str) {
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let line = log_line(
        recording,
        chrono::Utc::now().timestamp(),
        attempt,
        what,
        why,
    );
    let text = shortened(&(old + &line), LOG_BYTES).to_string();
    if let Err(e) = std::fs::write(file, text) {
        log::warn!("youtube: writing the upload log: {e}");
    }
}

fn log_line(recording: &Path, now: i64, attempt: u32, what: &str, why: &str) -> String {
    let at = chrono::DateTime::from_timestamp(now, 0).unwrap_or_default();
    let at = at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let name = recording.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let date: String = name
        .chars()
        .take_while(|c| !c.is_whitespace())
        .take(16)
        .collect();
    format!("{at} {date} attempt {attempt} {what}: {}\n", clean(why))
}

/// Without addresses, folders and file names: they may hold tokens or names.
fn clean(why: &str) -> String {
    let odd = |w: &&str| !w.contains(['/', '\\', '@']) && !w.contains(".mp4");
    why.split_whitespace()
        .filter(odd)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The last whole lines that fit.
fn shortened(text: &str, most: usize) -> &str {
    let from = text.len().saturating_sub(most);
    let cut = |(i, _): (usize, char)| (i + 1 >= from).then_some(i + 1);
    match from {
        0 => text,
        _ => {
            &text[text
                .char_indices()
                .filter(|(_, c)| *c == '\n')
                .find_map(cut)
                .unwrap_or(0)..]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::youtube::uploads::UploadBook;

    #[test]
    fn reasons_are_read_from_old_and_new_messages() {
        use Reason::*;
        for (m, r) in [
            ("editing the video: splitting the video failed: av_interleaved_write_frame(): No space left on device", DiskFull),
            ("editing the video: Der er ikke nok plads. (os error 112)", DiskFull),
            ("editing the video: ffprobe: could not start (program not found (os error 2)); is ffmpeg installed and on PATH?", NoFfmpeg),
            ("editing the video: ffprobe failed: [mov] moov atom not found", Broken),
            ("the video file has no index: it was not finished", Broken),
            ("cannot read the file: (os error 2)", Missing),
            ("network: error sending request for url (https://www.googleapis.com/x)", Network),
            ("the upload stalled for 2 minutes", Network),
            ("editing the video: reaching Riot's API: error sending request", Network),
            ("editing the video: Riot's API answered 503", Server),
            ("YouTube answered 503: Backend Error (backendError)", Server),
            ("YouTube has the whole file but did not finish", Server),
            ("the upload session expired twice", Server),
            ("Request had invalid authentication credentials. (authError)", SignedOut),
            ("Google refused the token request: HTTP 503 Service Unavailable", Server),
            ("limit (uploadLimitExceeded)", DailyLimit),
            ("Invalid title (invalidTitle)", Unknown),
            ("", Unknown),
        ] {
            assert_eq!(reason(m), r, "{m}");
        }
        assert_ne!(reason(UNSURE), Missing);
    }

    #[test]
    fn only_network_and_server_are_tried_again_with_growing_pauses() {
        let minutes: Vec<_> = (1..=MAX_AUTO_ATTEMPTS)
            .map(|n| pause(Reason::Network, n).map(|s| s / 60))
            .collect();
        let want = [1, 2, 4, 8, 16, 30, 30].map(Some);
        assert_eq!((&minutes[..7], minutes[7]), (&want[..], None));
        for r in [
            Reason::DiskFull,
            Reason::SignedOut,
            Reason::DailyLimit,
            Reason::Missing,
            Reason::Broken,
            Reason::NoFfmpeg,
            Reason::Unknown,
        ] {
            assert_eq!(pause(r, 1), None, "{r:?}");
        }
    }

    #[test]
    fn a_game_or_its_recording_holds_uploads_up() {
        assert!(waits(true, false, false), "being saved after the game");
        assert!(waits(false, true, false), "a game nobody records");
        assert!(!waits(false, false, false));
        assert!(!waits(true, true, true), "the user wants both");
    }

    #[test]
    fn a_row_says_what_happens_and_why() {
        let mut b = UploadBook::default();
        b.enqueue("a.mp4", 100, "private", 1);
        let mut u = Uploader {
            now: 1000,
            running: true,
            signed_in: true,
            ..Default::default()
        };
        let say = |b: &UploadBook, u: &Uploader| {
            let n = note(b.get("a.mp4").unwrap(), u).unwrap();
            (n.kind, n.label, n.why, n.all)
        };
        assert_eq!(say(&b, &u).2, "Next in line.");
        u.game = true;
        assert_eq!(say(&b, &u).2, "Goes on after the game.");
        u.game = false;
        b.retry_later("a.mp4", "network: gone", 1000);
        let (kind, label, why, _) = say(&b, &u);
        assert_eq!((kind, label.as_str()), (Kind::Waiting, "Waiting"));
        assert!(why.contains("could not be reached") && why.contains("Next try at"));

        b.start("a.mp4", "A");
        u.at_work = vec![("a.mp4".into(), None, 42)];
        assert_eq!(say(&b, &u).1, "Uploading 42%");

        b.fail(
            "a.mp4",
            "splitting the video failed: No space left on device",
        );
        let (kind, label, why, all) = say(&b, &u);
        assert_eq!((kind, all), (Kind::Failed, true));
        assert_eq!(label, "Upload failed, retry");
        assert!(why.contains("full"));

        b.fail("a.mp4", "cannot read the file: gone");
        assert!(!say(&b, &u).3, "nothing there to upload");
        b.fail("a.mp4", UNSURE);
        assert_eq!(say(&b, &u).0, Kind::Asks);
        b.fail("a.mp4", &too_short(367.0, 1920.0).unwrap());
        let (kind, _, why, all) = say(&b, &u);
        assert_eq!((kind, all), (Kind::Asks, false));
        assert_eq!(why, "Only 6 of 32 minutes were recorded.");
        assert!(b.retry("a.mp4", true) && b.get("a.mp4").unwrap().short_ok);
        let full = no_room("A:", &drive_room::line(2_000_000_000, 7_200_000_000));
        b.defer("a.mp4", &full, 1060);
        let (kind, _, why, _) = say(&b, &u);
        assert_eq!(kind, Kind::Waiting);
        assert!(
            why.starts_with("Not enough room on A: 2.0 GB are free"),
            "{why}"
        );
        b.done("a.mp4", "id", 5);
        assert!(note(b.get("a.mp4").unwrap(), &u).is_none());
    }

    #[test]
    fn only_a_much_shorter_video_is_asked_about() {
        assert!(too_short(1900.0, 1800.0).is_none(), "with loading screen");
        assert!(too_short(1500.0, 1800.0).is_none(), "joined late");
        assert!(too_short(100.0, 200.0).is_none(), "a remake");
        assert!(too_short(0.0, 1800.0).is_none(), "length not known");
    }

    #[test]
    fn the_log_names_no_one() {
        let m = "reading C:\\Users\\Some\\2026-12-18_17-03 Ashe.mp4: url (https://x/y?token=z) (os error 2)";
        assert_eq!(clean(m), "reading url (os error 2)");
        let p = Path::new("V:/rec/2026-12-18_17-03 Ashe.mp4");
        assert_eq!(
            log_line(p, 0, 2, "failed", "x"),
            "1970-01-01T00:00:00Z 2026-12-18_17-03 attempt 2 failed: x\n"
        );
        assert_eq!(shortened("aaaa\nbbbb\ncc\n", 9), "bbbb\ncc\n");
        assert_eq!(shortened("aa\n", 9), "aa\n");
    }

    #[test]
    fn an_upload_is_known_by_its_title_and_time() {
        let list = [
            ("new".to_string(), "Jinx vs Ashe".to_string(), 5000),
            ("old".to_string(), "Lux vs Zed".to_string(), 100),
        ];
        assert_eq!(
            same_video(&list, "Jinx vs Ashe", 5100).as_deref(),
            Some("new")
        );
        assert_eq!(same_video(&list, "Lux vs Zed", 5000), None, "an older one");
        assert_eq!(same_video(&list, "Lux", 0), None);
    }

    #[test]
    fn an_unfinished_mp4_is_not_playable() {
        let part = |kind: &str, size: u32, there: usize| {
            let mut v = size.to_be_bytes().to_vec();
            v.extend(kind.as_bytes());
            v.resize(there, 0);
            v
        };
        let ok = |parts: &[Vec<u8>]| playable(&mut std::io::Cursor::new(parts.concat())).unwrap();
        let (ftyp, moov) = (part("ftyp", 24, 24), part("moov", 32, 32));
        let (mdat, cut) = (part("mdat", 64, 64), part("mdat", 900, 64));
        assert!(ok(&[ftyp.clone(), mdat.clone(), moov.clone()]));
        assert!(ok(&[ftyp.clone(), moov.clone(), mdat.clone()]));
        assert!(!ok(&[ftyp.clone(), mdat.clone()]), "no index");
        assert!(!ok(&[ftyp.clone(), cut.clone()]), "cut off");
        assert!(!ok(&[ftyp.clone(), moov.clone(), cut.clone()]), "half");
        let moof = part("moof", 24, 24);
        assert!(ok(&[ftyp, moov, moof, cut]), "fragments play");
        assert!(!ok(&[]));
    }
}
