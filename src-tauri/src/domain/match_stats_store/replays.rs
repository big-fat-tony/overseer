//! The replay (.rofl) of each own game: whether it is downloaded, where the file is, and, while
//! it isn't, when to try again. One row per game in the `replays` table.

use super::MatchStatsStore;
use crate::domain::sync_ext::LockExt;
use anyhow::Result;
use rusqlite::{params, OptionalExtension, Row};

/// Still to be downloaded.
pub const PENDING: &str = "pending";
/// The file is complete at `path`.
pub const DONE: &str = "done";
/// The client says there is no replay to be had; not tried again.
pub const UNAVAILABLE: &str = "unavailable";

/// Times are Unix milliseconds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Replay {
    pub game_id: i64,
    /// The shard the game was played on, like EUW1; it is in the file's name.
    pub platform: String,
    pub queue_id: i64,
    /// Like 16.24. None until the client told it.
    pub patch: Option<String>,
    /// `PENDING`, `DONE` or `UNAVAILABLE`.
    pub status: String,
    /// The last state the League client reported for this replay.
    pub client_state: Option<String>,
    /// How often the client was asked in vain, which sets the wait until the next try.
    pub tries: i64,
    pub first_try_at: Option<i64>,
    /// When the client was last asked to download it.
    pub requested_at: Option<i64>,
    pub next_try_at: i64,
    pub path: Option<String>,
    /// The file's size at the last look.
    pub size: Option<i64>,
}

const COLUMNS: &str = "game_id, platform, queue_id, patch, status, client_state, tries,
    first_try_at, requested_at, next_try_at, path, size";

fn from_row(r: &Row) -> rusqlite::Result<Replay> {
    Ok(Replay {
        game_id: r.get(0)?,
        platform: r.get(1)?,
        queue_id: r.get(2)?,
        patch: r.get(3)?,
        status: r.get(4)?,
        client_state: r.get(5)?,
        tries: r.get(6)?,
        first_try_at: r.get(7)?,
        requested_at: r.get(8)?,
        next_try_at: r.get(9)?,
        path: r.get(10)?,
        size: r.get(11)?,
    })
}

impl MatchStatsStore {
    /// Remembers a game whose replay is wanted. A game already known is left as it is.
    pub fn add_replay(
        &self,
        game_id: i64,
        platform: &str,
        queue_id: i64,
        patch: Option<&str>,
        next_try_at: i64,
    ) -> Result<bool> {
        let n = self.conn.lock_or_recover().execute(
            "INSERT OR IGNORE INTO replays (game_id, platform, queue_id, patch, status, next_try_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![game_id, platform, queue_id, patch, PENDING, next_try_at],
        )?;
        Ok(n > 0)
    }

    pub fn save_replay(&self, r: &Replay) -> Result<()> {
        self.conn.lock_or_recover().execute(
            &format!(
                "INSERT OR REPLACE INTO replays ({COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"
            ),
            params![
                r.game_id,
                r.platform,
                r.queue_id,
                r.patch,
                r.status,
                r.client_state,
                r.tries,
                r.first_try_at,
                r.requested_at,
                r.next_try_at,
                r.path,
                r.size
            ],
        )?;
        Ok(())
    }

    pub fn replay(&self, game_id: i64) -> Result<Option<Replay>> {
        Ok(self
            .conn
            .lock_or_recover()
            .query_row(
                &format!("SELECT {COLUMNS} FROM replays WHERE game_id = ?1"),
                [game_id],
                from_row,
            )
            .optional()?)
    }

    /// Replays still to be downloaded from `platform`, newest game first.
    pub fn pending_replays(&self, platform: &str) -> Result<Vec<Replay>> {
        let conn = self.conn.lock_or_recover();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM replays WHERE status = ?1 AND platform = ?2
             ORDER BY game_id DESC"
        ))?;
        let rows = stmt.query_map([PENDING, platform], from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Replays that are here: game id and file, newest game first.
    pub fn done_replays(&self) -> Result<Vec<(i64, String)>> {
        let conn = self.conn.lock_or_recover();
        let mut stmt = conn.prepare(
            "SELECT game_id, path FROM replays WHERE status = ?1 AND path IS NOT NULL
             ORDER BY game_id DESC",
        )?;
        let rows = stmt.query_map([DONE], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Makes every pending replay of `platform` due now, with its waits starting over.
    pub fn retry_replays_now(&self, platform: &str, now: i64) -> Result<()> {
        self.conn.lock_or_recover().execute(
            "UPDATE replays SET next_try_at = ?1, tries = 0, requested_at = NULL
             WHERE status = ?2 AND platform = ?3",
            params![now, PENDING, platform],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_game_is_not_added_again() {
        let s = MatchStatsStore::in_memory().unwrap();
        assert!(s.add_replay(7, "EUW1", 420, None, 5).unwrap());
        let mut r = s.replay(7).unwrap().unwrap();
        r.status = DONE.into();
        r.path = Some("C:/x.rofl".into());
        s.save_replay(&r).unwrap();
        assert!(!s.add_replay(7, "EUW1", 420, Some("16.24"), 9).unwrap());
        assert_eq!(s.replay(7).unwrap().unwrap(), r);
        assert!(s.pending_replays("EUW1").unwrap().is_empty());
    }

    #[test]
    fn pending_replays_are_per_platform_newest_first() {
        let s = MatchStatsStore::in_memory().unwrap();
        for (id, platform) in [(1, "EUW1"), (3, "EUW1"), (2, "EUN1")] {
            s.add_replay(id, platform, 420, None, 0).unwrap();
        }
        let ids: Vec<i64> = s
            .pending_replays("EUW1")
            .unwrap()
            .iter()
            .map(|r| r.game_id)
            .collect();
        assert_eq!(ids, [3, 1]);
    }
}
