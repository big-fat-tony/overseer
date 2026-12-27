//! A replay the user wants to see now, whether or not replays are downloaded by themselves: what
//! stands in the way of it, or how far it is.

use anyhow::Result;
use serde_json::Value;

use super::{now_ms, patch_of, ReplayService, DAY, PLAYING};
use crate::domain::match_stats_store::replays::{Replay, DONE, PENDING, UNAVAILABLE};
use crate::domain::sync_ext::LockExt;

#[derive(Debug, Clone, PartialEq)]
pub enum Fetch {
    /// The League client isn't open, or nobody is signed in.
    NoClient,
    /// The signed-in account is on another server than the game; the game's, when known.
    OtherServer(Option<String>),
    /// Nothing is downloaded while a game is played.
    Playing,
    /// The client can't have it: too old, or no longer kept.
    Gone,
    /// Downloads are held up until then, Unix milliseconds.
    Held { until: i64, limited: bool },
    /// Being downloaded, 0 to 100.
    Busy(i64),
    /// The file is there.
    Done,
}

/// The same number is given to games on several servers; the right one started at this time.
const SAME_START: i64 = 15 * super::MINUTE;

impl ReplayService {
    /// Asks for a game's replay and says how far it is; to be called again until it is there.
    /// `played_at`: when the game started, Unix milliseconds, when that is known.
    pub async fn fetch(&self, id: i64, played_at: Option<i64>, again: bool) -> Result<Fetch> {
        let phase = self.api.get("/lol-gameflow/v1/gameflow-phase").await;
        let Ok(phase) = phase else {
            return Ok(Fetch::NoClient);
        };
        if phase.as_str().is_some_and(|p| PLAYING.contains(&p)) {
            return Ok(Fetch::Playing);
        }
        let Ok(platform) = self.platform().await else {
            return Ok(Fetch::NoClient);
        };
        let now = now_ms();
        let row = match self.store.replay(id)? {
            Some(r) => r,
            None => match self.look_up(id, played_at, &platform, now).await? {
                Ok(r) => r,
                Err(why) => return Ok(why),
            },
        };
        if row.platform != platform {
            return Ok(Fetch::OtherServer(Some(row.platform)));
        }
        let there = (row.path.as_ref()).is_some_and(|p| std::path::Path::new(p).is_file());
        if row.status == DONE && there {
            return Ok(Fetch::Done);
        }
        if row.status == UNAVAILABLE && !again {
            return Ok(Fetch::Gone);
        }
        let old = played_at.is_some_and(|t| now - t > DAY);
        let first = self.wanted.lock_or_recover().insert(id, old).is_none();
        if row.status != PENDING || first || again {
            // from the start: the file is gone, or it was given up on
            self.store.save_replay(&Replay {
                status: PENDING.into(),
                next_try_at: now,
                tries: 0,
                first_try_at: None,
                path: None,
                size: None,
                ..row
            })?;
            self.wake.notify_one();
        }
        if self.is_current(id) {
            let meta = self.replay_metadata(id).await;
            let part = meta.and_then(|m| m.get("downloadProgress")?.as_i64());
            return Ok(Fetch::Busy(part.unwrap_or(0).clamp(0, 100)));
        }
        let mut s = self.session.lock_or_recover();
        let limited = s.limited();
        Ok(match s.held_until(now) {
            Some(until) => Fetch::Held {
                until,
                limited: limited || s.trouble.is_none(),
            },
            None => Fetch::Busy(0),
        })
    }

    /// A game overseer never noted: the client's match history knows it, when it was played on
    /// the server of the signed-in account.
    async fn look_up(
        &self,
        id: i64,
        played_at: Option<i64>,
        platform: &str,
        now: i64,
    ) -> Result<std::result::Result<Replay, Fetch>> {
        let path = format!("/lol-match-history/v1/games/{id}");
        let Ok(game) = self.api.get(&path).await else {
            return Ok(Err(Fetch::OtherServer(None)));
        };
        let number = |k: &str| game.get(k).and_then(Value::as_i64);
        let started = number("gameCreation").unwrap_or(0);
        if played_at.is_some_and(|t| (t - started).abs() > SAME_START) {
            return Ok(Err(Fetch::OtherServer(None)));
        }
        let text = |v: &Value| v.as_str().and_then(patch_of);
        let patch = game.get("gameVersion").and_then(text);
        let queue = number("queueId").unwrap_or(0);
        (self.store).add_replay(id, platform, queue, patch.as_deref(), now)?;
        Ok(self.store.replay(id)?.ok_or(Fetch::NoClient))
    }

    /// Whether the user waits for one of the replays still to be downloaded.
    pub(super) fn waited_for(&self) -> bool {
        let mut wanted = self.wanted.lock_or_recover();
        wanted.retain(|id, _| {
            let row = self.store.replay(*id).ok().flatten();
            row.is_some_and(|r| r.status == PENDING)
        });
        !wanted.is_empty()
    }

    /// Whether the user waits for this one; and then, whether the game was long ago, so that a
    /// replay the server doesn't have isn't on its way either.
    pub(super) fn is_wanted(&self, id: i64) -> Option<bool> {
        self.wanted.lock_or_recover().get(&id).copied()
    }
}
