//! Recorded games in a SQLite database (`match-stats.db` in the app's data folder),
//! one row per game, one column per stat, so it can be queried with any SQLite tool.

use crate::domain::match_stats::{LpChange, MatchRecord, Placement, PlayerLine, RankSnapshot};
use crate::domain::match_timeline::{Frame, GameEvent, Timeline};
use crate::domain::sync_ext::LockExt;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

pub mod replays;

/// Each entry moves the schema one version up; `PRAGMA user_version` says how many have run.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE games (
        game_id            INTEGER PRIMARY KEY,
        played_at          INTEGER NOT NULL,  -- game start, Unix ms
        duration_s         INTEGER NOT NULL,
        queue_id           INTEGER NOT NULL,
        game_mode          TEXT    NOT NULL,
        position           TEXT,              -- TOP JUNGLE MIDDLE BOTTOM UTILITY
        win                INTEGER NOT NULL,
        remake             INTEGER NOT NULL,
        source             TEXT    NOT NULL,  -- live | history
        champion_id        INTEGER NOT NULL,
        kills              INTEGER NOT NULL,
        deaths             INTEGER NOT NULL,
        assists            INTEGER NOT NULL,
        cs                 INTEGER NOT NULL,
        gold               INTEGER NOT NULL,
        opp_champion_id    INTEGER,           -- enemy in the same position, when known
        opp_kills          INTEGER,
        opp_deaths         INTEGER,
        opp_assists        INTEGER,
        opp_cs             INTEGER,
        opp_gold           INTEGER,
        lp_queue_type      TEXT,              -- ranked games with a known LP change
        lp_before_tier     TEXT,
        lp_before_division TEXT,
        lp_before_lp       INTEGER,
        lp_after_tier      TEXT,
        lp_after_division  TEXT,
        lp_after_lp        INTEGER,
        lp_delta           INTEGER
    );
    CREATE INDEX games_played_at ON games (played_at);
", "
    -- The lane minute by minute: you, your opponent, and in bot lane both duo partners.
    CREATE TABLE frames (
        game_id INTEGER NOT NULL REFERENCES games (game_id) ON DELETE CASCADE,
        slot    TEXT    NOT NULL,  -- me | opp | allyDuo | enemyDuo
        minute  INTEGER NOT NULL,
        t_ms    INTEGER NOT NULL,
        gold    INTEGER NOT NULL,  -- total gold earned so far
        cs      INTEGER NOT NULL,  -- minions plus monsters so far
        xp      INTEGER NOT NULL,
        level   INTEGER NOT NULL,
        PRIMARY KEY (game_id, slot, minute)
    );
    -- Your kills, deaths and assists, your opponent's other deaths, and objectives.
    CREATE TABLE events (
        game_id      INTEGER NOT NULL REFERENCES games (game_id) ON DELETE CASCADE,
        t_ms         INTEGER NOT NULL,
        kind         TEXT    NOT NULL,  -- kill death assist dragon herald grubs baron atakhan tower inhibitor
        subject      TEXT    NOT NULL,  -- me | opp for champion kills, ally | enemy for objectives
        participants INTEGER NOT NULL,  -- killer plus assists
        detail       TEXT,              -- dragon type or tower lane
        x            INTEGER NOT NULL,
        y            INTEGER NOT NULL
    );
    CREATE INDEX events_game ON events (game_id, t_ms);
", "
    -- Pocket gold per minute, and items, levels and skill points as events. Timelines stored
    -- before this keep version 1 and are fetched again on the next import.
    ALTER TABLE frames ADD COLUMN current_gold INTEGER;
    ALTER TABLE games ADD COLUMN timeline_version INTEGER NOT NULL DEFAULT 0;
    UPDATE games SET timeline_version = 1
     WHERE EXISTS (SELECT 1 FROM frames f WHERE f.game_id = games.game_id);
", "
    -- Placement games: JSON of domain::match_stats::Placement, set instead of the LP columns.
    ALTER TABLE games ADD COLUMN placement TEXT;
", "
    -- The replay file of each own game, also of games not in `games` yet (see `replays`).
    CREATE TABLE replays (
        game_id      INTEGER PRIMARY KEY,
        platform     TEXT    NOT NULL,  -- EUW1, EUN1, ...
        queue_id     INTEGER NOT NULL,
        patch        TEXT,              -- 16.24
        status       TEXT    NOT NULL,  -- pending | done | unavailable
        client_state TEXT,              -- the League client's last word on it
        tries        INTEGER NOT NULL DEFAULT 0,
        first_try_at INTEGER,           -- times in Unix ms
        requested_at INTEGER,
        next_try_at  INTEGER NOT NULL,
        path         TEXT,              -- the .rofl, once done
        size         INTEGER
    );
"];

/// What a stored timeline holds; older ones are fetched again by the next import.
pub const TIMELINE_VERSION: i64 = 2;

const COLUMNS: &str =
    "game_id, played_at, duration_s, queue_id, game_mode, position, win, remake, source,
    champion_id, kills, deaths, assists, cs, gold,
    opp_champion_id, opp_kills, opp_deaths, opp_assists, opp_cs, opp_gold,
    lp_queue_type, lp_before_tier, lp_before_division, lp_before_lp,
    lp_after_tier, lp_after_division, lp_after_lp, lp_delta, placement";

/// Set after the game by Match Stats; an upsert without them keeps what is stored.
const KEPT_COLUMNS: [&str; 9] = [
    "lp_queue_type",
    "lp_before_tier",
    "lp_before_division",
    "lp_before_lp",
    "lp_after_tier",
    "lp_after_division",
    "lp_after_lp",
    "lp_delta",
    "placement",
];

pub struct MatchStatsStore {
    conn: Mutex<Connection>,
}

impl MatchStatsStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Every game with its timeline, oldest first.
    pub fn list(&self) -> Result<Vec<MatchRecord>> {
        let conn = self.conn.lock_or_recover();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM games ORDER BY played_at, game_id"
        ))?;
        let mut games: Vec<MatchRecord> = stmt
            .query_map([], from_row)?
            .collect::<rusqlite::Result<_>>()?;

        let mut timelines: HashMap<i64, Timeline> = HashMap::new();
        let mut stmt = conn.prepare(
            "SELECT game_id, slot, minute, t_ms, gold, cs, xp, level, current_gold FROM frames
             ORDER BY game_id, minute, slot",
        )?;
        for row in stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                Frame {
                    slot: r.get(1)?,
                    minute: r.get(2)?,
                    t_ms: r.get(3)?,
                    gold: r.get(4)?,
                    cs: r.get(5)?,
                    xp: r.get(6)?,
                    level: r.get(7)?,
                    current_gold: r.get(8)?,
                },
            ))
        })? {
            let (id, frame) = row?;
            timelines.entry(id).or_default().frames.push(frame);
        }
        let mut stmt = conn.prepare(
            "SELECT game_id, t_ms, kind, subject, participants, detail, x, y FROM events
             ORDER BY game_id, t_ms",
        )?;
        for row in stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                GameEvent {
                    t_ms: r.get(1)?,
                    kind: r.get(2)?,
                    subject: r.get(3)?,
                    participants: r.get(4)?,
                    detail: r.get(5)?,
                    x: r.get(6)?,
                    y: r.get(7)?,
                },
            ))
        })? {
            let (id, event) = row?;
            if let Some(t) = timelines.get_mut(&id) {
                t.events.push(event);
            }
        }
        for g in &mut games {
            g.timeline = timelines.remove(&g.game_id);
        }
        Ok(games)
    }

    /// Ids of recorded games with no timeline, or one stored before it held everything it
    /// holds now.
    pub fn without_timeline(&self) -> Result<Vec<i64>> {
        let conn = self.conn.lock_or_recover();
        let mut stmt = conn.prepare("SELECT game_id FROM games WHERE timeline_version < ?1")?;
        let ids = stmt.query_map([TIMELINE_VERSION], |r| r.get(0))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }

    pub fn source_of(&self, game_id: i64) -> Result<Option<String>> {
        let conn = self.conn.lock_or_recover();
        Ok(conn
            .query_row(
                "SELECT source FROM games WHERE game_id = ?1",
                [game_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// When a game started, Unix milliseconds.
    pub fn played_at(&self, game_id: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .lock_or_recover()
            .query_row(
                "SELECT played_at FROM games WHERE game_id = ?1",
                [game_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The champion the user played in a game, by its number.
    pub fn champion(&self, game_id: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .lock_or_recover()
            .query_row(
                "SELECT champion_id FROM games WHERE game_id = ?1",
                [game_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn contains(&self, game_id: i64) -> Result<bool> {
        let conn = self.conn.lock_or_recover();
        Ok(conn
            .query_row("SELECT 1 FROM games WHERE game_id = ?1", [game_id], |_| {
                Ok(())
            })
            .optional()?
            .is_some())
    }

    /// Adds the game, or replaces it while keeping an LP change already known. A timeline in
    /// the record replaces the stored one; none keeps it.
    pub fn upsert(&self, r: &MatchRecord) -> Result<()> {
        let opp = r.opponent.as_ref();
        let lp = r.lp.as_ref();
        let placement = r
            .placement
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let keep_lp = KEPT_COLUMNS
            .iter()
            .map(|c| format!("{c} = COALESCE(excluded.{c}, games.{c})"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO games ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30)
             ON CONFLICT (game_id) DO UPDATE SET
                played_at = excluded.played_at, duration_s = excluded.duration_s,
                queue_id = excluded.queue_id, game_mode = excluded.game_mode,
                position = excluded.position, win = excluded.win, remake = excluded.remake,
                source = excluded.source, champion_id = excluded.champion_id,
                kills = excluded.kills, deaths = excluded.deaths, assists = excluded.assists,
                cs = excluded.cs, gold = excluded.gold,
                opp_champion_id = excluded.opp_champion_id, opp_kills = excluded.opp_kills,
                opp_deaths = excluded.opp_deaths, opp_assists = excluded.opp_assists,
                opp_cs = excluded.opp_cs, opp_gold = excluded.opp_gold, {keep_lp}"
        );
        let mut conn = self.conn.lock_or_recover();
        let tx = conn.transaction()?;
        tx.execute(
            &sql,
            params![
                r.game_id,
                r.played_at,
                r.duration_s,
                r.queue_id,
                r.game_mode,
                r.position,
                r.win,
                r.remake,
                r.source,
                r.me.champion_id,
                r.me.kills,
                r.me.deaths,
                r.me.assists,
                r.me.cs,
                r.me.gold,
                opp.map(|o| o.champion_id),
                opp.map(|o| o.kills),
                opp.map(|o| o.deaths),
                opp.map(|o| o.assists),
                opp.map(|o| o.cs),
                opp.map(|o| o.gold),
                lp.map(|l| &l.queue_type),
                lp.map(|l| &l.before.tier),
                lp.map(|l| &l.before.division),
                lp.map(|l| l.before.lp),
                lp.map(|l| &l.after.tier),
                lp.map(|l| &l.after.division),
                lp.map(|l| l.after.lp),
                lp.map(|l| l.delta),
                placement,
            ],
        )?;
        if let Some(t) = &r.timeline {
            tx.execute("DELETE FROM frames WHERE game_id = ?1", [r.game_id])?;
            tx.execute("DELETE FROM events WHERE game_id = ?1", [r.game_id])?;
            let mut ins = tx.prepare(
                "INSERT OR REPLACE INTO frames (game_id, slot, minute, t_ms, gold, cs, xp, level, current_gold)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for f in &t.frames {
                ins.execute(params![
                    r.game_id,
                    f.slot,
                    f.minute,
                    f.t_ms,
                    f.gold,
                    f.cs,
                    f.xp,
                    f.level,
                    f.current_gold
                ])?;
            }
            let mut ins = tx.prepare(
                "INSERT INTO events (game_id, t_ms, kind, subject, participants, detail, x, y)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for e in &t.events {
                ins.execute(params![
                    r.game_id,
                    e.t_ms,
                    e.kind,
                    e.subject,
                    e.participants,
                    e.detail,
                    e.x,
                    e.y
                ])?;
            }
            drop(ins);
            tx.execute(
                "UPDATE games SET timeline_version = ?2 WHERE game_id = ?1",
                params![r.game_id, TIMELINE_VERSION],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_lp(&self, game_id: i64, lp: &LpChange) -> Result<()> {
        self.conn.lock_or_recover().execute(
            "UPDATE games SET lp_queue_type = ?2, lp_before_tier = ?3, lp_before_division = ?4,
                lp_before_lp = ?5, lp_after_tier = ?6, lp_after_division = ?7, lp_after_lp = ?8,
                lp_delta = ?9
             WHERE game_id = ?1",
            params![
                game_id,
                lp.queue_type,
                lp.before.tier,
                lp.before.division,
                lp.before.lp,
                lp.after.tier,
                lp.after.division,
                lp.after.lp,
                lp.delta
            ],
        )?;
        Ok(())
    }

    pub fn set_placement(&self, game_id: i64, placement: &Placement) -> Result<()> {
        self.conn.lock_or_recover().execute(
            "UPDATE games SET placement = ?2 WHERE game_id = ?1",
            params![game_id, serde_json::to_string(placement)?],
        )?;
        Ok(())
    }

    pub fn delete(&self, game_id: i64) -> Result<()> {
        self.conn
            .lock_or_recover()
            .execute("DELETE FROM games WHERE game_id = ?1", [game_id])?;
        Ok(())
    }
}

fn from_row(row: &Row) -> rusqlite::Result<MatchRecord> {
    let opponent = match row.get::<_, Option<i64>>("opp_champion_id")? {
        Some(champion_id) => Some(PlayerLine {
            champion_id,
            kills: row.get("opp_kills")?,
            deaths: row.get("opp_deaths")?,
            assists: row.get("opp_assists")?,
            cs: row.get("opp_cs")?,
            gold: row.get("opp_gold")?,
        }),
        None => None,
    };
    let lp = match row.get::<_, Option<i64>>("lp_delta")? {
        Some(delta) => Some(LpChange {
            queue_type: row.get("lp_queue_type")?,
            before: RankSnapshot {
                tier: row.get("lp_before_tier")?,
                division: row.get("lp_before_division")?,
                lp: row.get("lp_before_lp")?,
            },
            after: RankSnapshot {
                tier: row.get("lp_after_tier")?,
                division: row.get("lp_after_division")?,
                lp: row.get("lp_after_lp")?,
            },
            delta,
        }),
        None => None,
    };
    // An unreadable placement is dropped rather than failing the whole history.
    let placement = row
        .get::<_, Option<String>>("placement")?
        .and_then(|j| serde_json::from_str::<Placement>(&j).ok());
    Ok(MatchRecord {
        game_id: row.get("game_id")?,
        played_at: row.get("played_at")?,
        duration_s: row.get("duration_s")?,
        queue_id: row.get("queue_id")?,
        game_mode: row.get("game_mode")?,
        position: row.get("position")?,
        win: row.get("win")?,
        remake: row.get("remake")?,
        me: PlayerLine {
            champion_id: row.get("champion_id")?,
            kills: row.get("kills")?,
            deaths: row.get("deaths")?,
            assists: row.get("assists")?,
            cs: row.get("cs")?,
            gold: row.get("gold")?,
        },
        opponent,
        lp,
        placement,
        source: row.get("source")?,
        timeline: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(game_id: i64, played_at: i64) -> MatchRecord {
        MatchRecord {
            game_id,
            played_at,
            duration_s: 1800,
            queue_id: 420,
            game_mode: "CLASSIC".into(),
            position: Some("MIDDLE".into()),
            win: true,
            remake: false,
            me: PlayerLine {
                champion_id: 103,
                kills: 7,
                deaths: 2,
                assists: 9,
                cs: 230,
                gold: 12500,
            },
            opponent: Some(PlayerLine {
                champion_id: 134,
                kills: 2,
                deaths: 7,
                assists: 3,
                cs: 190,
                gold: 9800,
            }),
            lp: None,
            placement: None,
            source: "live".into(),
            timeline: None,
        }
    }

    fn lp(delta: i64) -> LpChange {
        let rank = |lp| RankSnapshot {
            tier: "GOLD".into(),
            division: "IV".into(),
            lp,
        };
        LpChange {
            queue_type: "RANKED_SOLO_5x5".into(),
            before: rank(40),
            after: rank(40 + delta),
            delta,
        }
    }

    #[test]
    fn round_trips_oldest_first() {
        let s = MatchStatsStore::in_memory().unwrap();
        let mut late = record(2, 2000);
        late.opponent = None;
        late.position = None;
        s.upsert(&late).unwrap();
        s.upsert(&record(1, 1000)).unwrap();
        let all = s.list().unwrap();
        assert_eq!(all, vec![record(1, 1000), late]);
        assert!(s.contains(1).unwrap());
        assert!(!s.contains(3).unwrap());
    }

    #[test]
    fn re_recording_keeps_a_known_lp_change() {
        let s = MatchStatsStore::in_memory().unwrap();
        s.upsert(&record(1, 1000)).unwrap();
        s.set_lp(1, &lp(22)).unwrap();
        let mut again = record(1, 1000);
        again.source = "history".into();
        s.upsert(&again).unwrap();
        let got = &s.list().unwrap()[0];
        assert_eq!(got.lp, Some(lp(22)));
        assert_eq!(got.source, "history");
    }

    #[test]
    fn placement_is_stored_and_kept() {
        let s = MatchStatsStore::in_memory().unwrap();
        s.upsert(&record(1, 1000)).unwrap();
        let p = Placement {
            queue_type: "RANKED_SOLO_5x5".into(),
            played: 5,
            total: 5,
            placed: Some(RankSnapshot {
                tier: "GOLD".into(),
                division: "I".into(),
                lp: 12,
            }),
        };
        s.set_placement(1, &p).unwrap();
        assert_eq!(s.list().unwrap()[0].placement, Some(p.clone()));
        // Importing the game again doesn't lose it.
        s.upsert(&record(1, 1000)).unwrap();
        let got = &s.list().unwrap()[0];
        assert_eq!(got.placement, Some(p));
        assert_eq!(got.lp, None);
    }

    fn timeline() -> Timeline {
        let frame = |slot: &str, minute| Frame {
            slot: slot.into(),
            minute,
            t_ms: minute * 60000,
            gold: 500 + minute * 300,
            cs: minute * 8,
            xp: minute * 400,
            level: 1 + minute / 2,
            current_gold: Some(minute * 50),
        };
        Timeline {
            frames: vec![
                frame("me", 0),
                frame("opp", 0),
                frame("me", 1),
                frame("opp", 1),
            ],
            events: vec![GameEvent {
                t_ms: 65000,
                kind: "death".into(),
                subject: "me".into(),
                participants: 2,
                detail: None,
                x: 10000,
                y: 1500,
            }],
        }
    }

    #[test]
    fn timelines_from_before_items_are_fetched_again() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.execute_batch(MIGRATIONS[1]).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute(
            "INSERT INTO games (game_id, played_at, duration_s, queue_id, game_mode, win, remake,
                source, champion_id, kills, deaths, assists, cs, gold)
             VALUES (7, 1, 1800, 420, 'CLASSIC', 1, 0, 'history', 22, 1, 2, 3, 200, 10000),
                    (8, 2, 1800, 420, 'CLASSIC', 1, 0, 'history', 22, 1, 2, 3, 200, 10000)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO frames (game_id, slot, minute, t_ms, gold, cs, xp, level)
             VALUES (7, 'me', 1, 60000, 500, 0, 0, 1)",
            [],
        )
        .unwrap();

        let s = MatchStatsStore::init(conn).unwrap();
        assert_eq!(s.without_timeline().unwrap(), vec![7, 8]);
        let got = s.list().unwrap();
        assert_eq!(
            got[0].timeline.as_ref().unwrap().frames[0].current_gold,
            None
        );

        let mut r = record(7, 1);
        r.timeline = Some(timeline());
        s.upsert(&r).unwrap();
        assert_eq!(s.without_timeline().unwrap(), vec![8]);
    }

    #[test]
    fn timeline_round_trips_and_survives_re_recording_without_one() {
        let s = MatchStatsStore::in_memory().unwrap();
        let mut r = record(1, 1000);
        r.timeline = Some(timeline());
        s.upsert(&r).unwrap();
        s.upsert(&record(2, 2000)).unwrap();
        assert_eq!(s.without_timeline().unwrap(), vec![2]);

        s.upsert(&record(1, 1000)).unwrap();
        let got = s.list().unwrap();
        assert_eq!(got[0].timeline, Some(timeline()));
        assert_eq!(got[1].timeline, None);
    }

    #[test]
    fn delete_removes_the_game_and_its_timeline() {
        let s = MatchStatsStore::in_memory().unwrap();
        let mut r = record(1, 1000);
        r.timeline = Some(timeline());
        s.upsert(&r).unwrap();
        s.delete(1).unwrap();
        assert!(s.list().unwrap().is_empty());
        let conn = s.conn.lock().unwrap();
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM frames", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }
}
