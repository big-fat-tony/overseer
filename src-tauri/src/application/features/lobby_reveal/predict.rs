//! Guesses what a teammate will play when they haven't hovered anything yet, from the lobby
//! reveal: their most played champion lately. The pick strategy can then plan around it as if
//! it were hovered.
//!
//! Champ select cells are matched to revealed players by puuid when the client shows it, else
//! (ranked hides it) by an id both sides share (the alias, or an obfuscated id the champ select
//! chat room lists), else by a guess: the revealed player whose recent champion or most played
//! role fits the cell.

use crate::application::features::auto_pick_ban::ban_pick_request::Ally;
use crate::application::features::lobby_reveal::service::Lobby;
use std::collections::{HashMap, HashSet};

/// A slot on our team in champ select.
#[derive(Debug, Clone)]
pub struct Slot {
    /// "bottom", "utility", … (lower case); empty when the mode has no positions.
    pub position: String,
    /// Empty when the client hides who is in the slot (ranked).
    pub puuid: String,
    /// Locked or hovered; 0 when none.
    pub champion_id: i32,
    /// Everything that could name the hidden player in this slot: its obfuscated ids, its
    /// alias, and what the champ select chat room lists under those (see `exact`).
    pub ids: Vec<String>,
}

/// An id is only used to match when it is this long: short values are flags and counts.
const MIN_ID_LEN: usize = 4;

/// The values of a JSON object as match ids: strings (and, for addresses such as
/// "abc@champ-select.eu1.pvp.net", the part before the "@") and non-zero numbers, lower case.
pub fn leaf_ids(v: &serde_json::Value, out: &mut Vec<String>) {
    use serde_json::Value;
    match v {
        Value::String(s) => {
            let s = s.trim().to_lowercase();
            if let Some((local, _)) = s.split_once('@') {
                if local.len() >= MIN_ID_LEN {
                    out.push(local.to_string());
                }
            }
            if s.len() >= MIN_ID_LEN {
                out.push(s);
            }
        }
        Value::Number(n) => {
            let s = n.to_string();
            if s != "0" && s.len() >= MIN_ID_LEN {
                out.push(s);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| leaf_ids(x, out)),
        Value::Object(o) => o.values().for_each(|x| leaf_ids(x, out)),
        _ => {}
    }
}

/// Matches hidden players to open slots by an id they share: the alias, or an obfuscated id
/// the chat room lists for both. Only an id held by exactly one player and exactly one slot
/// counts, and only pairs that agree both ways are kept, so anything unclear is left to the
/// guess. Returns (player index, slot index) pairs.
fn exact(
    players: &[&crate::application::features::lobby_reveal::service::Player],
    open: &[&Slot],
) -> Vec<(usize, usize)> {
    let mut holders: HashMap<&str, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for (i, p) in players.iter().enumerate() {
        for id in p.ids.iter().collect::<HashSet<_>>() {
            holders.entry(id).or_default().0.push(i);
        }
    }
    for (j, s) in open.iter().enumerate() {
        for id in s.ids.iter().collect::<HashSet<_>>() {
            if let Some(h) = holders.get_mut(id.as_str()) {
                h.1.push(j);
            }
        }
    }
    let mut links: HashMap<usize, HashSet<usize>> = HashMap::new();
    let mut back: HashMap<usize, HashSet<usize>> = HashMap::new();
    for (id, (ps, ss)) in &holders {
        if let ([p], [s]) = (ps.as_slice(), ss.as_slice()) {
            log::debug!(
                "LobbyReveal: {} is in the {} slot (shared id {id})",
                players[*p].game_name,
                open[*s].position
            );
            links.entry(*p).or_default().insert(*s);
            back.entry(*s).or_default().insert(*p);
        }
    }
    let mut out: Vec<(usize, usize)> = links
        .iter()
        .filter(|(_, ss)| ss.len() == 1)
        .filter_map(|(p, ss)| {
            let s = *ss.iter().next()?;
            (back[&s].len() == 1).then_some((*p, s))
        })
        .collect();
    out.sort();
    out
}

/// How well a revealed player fits a hidden slot: their recent champion in it counts most,
/// then their usual role.
fn fit(player: &crate::application::features::lobby_reveal::service::Player, slot: &Slot) -> u32 {
    let Some(r) = player.recent.as_ref() else {
        return 0;
    };
    let mut score = 0;
    if slot.champion_id != 0
        && r.champions
            .iter()
            .any(|c| c.champion_id as i32 == slot.champion_id)
    {
        score += 3;
    }
    let pos = slot.position.to_ascii_uppercase();
    match r.roles.iter().position(|(role, _)| *role == pos) {
        Some(0) => score += 2,
        Some(_) => score += 1,
        None => {}
    }
    score
}

/// Which slot's position each revealed player has: puuid -> (position, sure). Sure when the
/// client shows the player in the slot, or their recent champion is in it; otherwise the
/// best overall match. Players without any fit are left out.
pub fn assign(lobby: &Lobby, slots: &[Slot]) -> HashMap<String, (String, bool)> {
    let mut out = HashMap::new();
    let mut open: Vec<&Slot> = Vec::new();
    for s in slots {
        let shown = !s.puuid.is_empty() && lobby.players.iter().any(|p| p.puuid == s.puuid);
        if shown {
            out.insert(s.puuid.clone(), (s.position.clone(), true));
        } else if !s.position.is_empty() {
            open.push(s);
        }
    }
    let hidden: Vec<_> = lobby
        .players
        .iter()
        .filter(|p| !out.contains_key(&p.puuid))
        .collect();
    let matched = exact(&hidden, &open);
    if matched.is_empty() && !hidden.is_empty() && !open.is_empty() {
        log::debug!("LobbyReveal: no shared id between players and slots; guessing positions");
    }
    for &(p, s) in &matched {
        out.insert(hidden[p].puuid.clone(), (open[s].position.clone(), true));
    }
    let hidden: Vec<_> = hidden
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !matched.iter().any(|(p, _)| p == i))
        .map(|(_, p)| p)
        .collect();
    let open: Vec<&Slot> = open
        .into_iter()
        .enumerate()
        .filter(|(j, _)| !matched.iter().any(|(_, s)| s == j))
        .map(|(_, s)| s)
        .collect();
    // every way to give the hidden players distinct open slots (at most 5! = 120)
    fn best(
        i: usize,
        players: &[&crate::application::features::lobby_reveal::service::Player],
        open: &[&Slot],
        used: &mut Vec<bool>,
        pick: &mut Vec<Option<usize>>,
        top: &mut (u32, Vec<Option<usize>>),
    ) {
        if i == players.len() {
            let total = pick
                .iter()
                .enumerate()
                .filter_map(|(p, s)| s.map(|s| fit(players[p], open[s])))
                .sum::<u32>();
            if total > top.0 {
                *top = (total, pick.clone());
            }
            return;
        }
        for s in 0..open.len() {
            if !used[s] {
                used[s] = true;
                pick.push(Some(s));
                best(i + 1, players, open, used, pick, top);
                pick.pop();
                used[s] = false;
            }
        }
        if players.len() > open.len() {
            pick.push(None);
            best(i + 1, players, open, used, pick, top);
            pick.pop();
        }
    }
    let mut top = (0, Vec::new());
    best(
        0,
        &hidden,
        &open,
        &mut vec![false; open.len()],
        &mut Vec::new(),
        &mut top,
    );
    for (p, s) in top.1.iter().enumerate() {
        let Some(s) = *s else { continue };
        let score = fit(hidden[p], open[s]);
        if score > 0 {
            out.insert(
                hidden[p].puuid.clone(),
                (open[s].position.clone(), score >= 3),
            );
        }
    }
    out
}

/// A teammate's cell in champ select, as far as the prediction needs it.
#[derive(Debug, Clone)]
pub struct Cell {
    /// "bottom", "utility", … (as champ select gives it, lower case); empty when unknown.
    pub position: String,
    /// Empty when the client hides it.
    pub puuid: String,
}

/// A champion counts as someone's main when they played it at least this often lately.
const MIN_GAMES: u32 = 2;

/// For each cell (teammates without a champion), the champion its player most likely plays,
/// leaving out `taken` (banned or locked). Cells with no confident guess are left out.
/// The revealed player in `cell`: by puuid, else the slot the page matched them to, else the
/// only player who mains the cell's role. Players in `used` are already placed.
fn player_in<'a>(
    lobby: &'a Lobby,
    cell: &Cell,
    used: &HashSet<&str>,
) -> Option<&'a crate::application::features::lobby_reveal::service::Player> {
    let by_puuid = (!cell.puuid.is_empty())
        .then(|| lobby.players.iter().find(|p| p.puuid == cell.puuid))
        .flatten();
    // the slot the page matched them to (exactly, or by champion or role)
    let by_slot = || {
        lobby.players.iter().find(|p| {
            !p.is_me
                && !used.contains(p.puuid.as_str())
                && p.position.as_deref() == Some(cell.position.as_str())
                && !cell.position.is_empty()
        })
    };
    by_puuid.or_else(by_slot).or_else(|| {
        if cell.position.is_empty() {
            return None;
        }
        let pos = cell.position.to_ascii_uppercase();
        let mut candidates = lobby.players.iter().filter(|p| {
            !p.is_me
                && !used.contains(p.puuid.as_str())
                && p.recent
                    .as_ref()
                    .and_then(|r| r.roles.first())
                    .is_some_and(|(role, _)| *role == pos)
        });
        let first = candidates.next()?;
        // two players who both main this role: no way to tell which is in the cell
        candidates.next().is_none().then_some(first)
    })
}

/// What the player in `cell` has played lately, as (champion id, games), most first; empty
/// when it isn't known who is in the cell.
pub fn history(lobby: &Lobby, cell: &Cell) -> Vec<(i32, u32)> {
    player_in(lobby, cell, &HashSet::new())
        .and_then(|p| p.recent.as_ref())
        .map(|r| {
            r.champions
                .iter()
                .map(|c| (c.champion_id as i32, c.games))
                .collect()
        })
        .unwrap_or_default()
}

/// A teammate's likely champion: their most played one lately that is still free.
#[derive(Debug, Clone, PartialEq)]
pub struct Likely {
    pub position: String,
    pub champion_id: i32,
    /// Games on it among `of` recent games.
    pub games: u32,
    pub of: u32,
}

/// The likely champion of the player in each cell, where it's known who that is.
pub fn likely(lobby: &Lobby, cells: &[Cell], taken: &HashSet<i32>) -> Vec<Likely> {
    let mut used = HashSet::<&str>::new();
    let mut out = Vec::new();
    for cell in cells {
        let Some(player) = player_in(lobby, cell, &used) else {
            continue;
        };
        used.insert(player.puuid.as_str());
        let Some(recent) = player.recent.as_ref() else {
            continue;
        };
        let main = recent
            .champions
            .iter()
            .find(|c| c.games >= MIN_GAMES && !taken.contains(&(c.champion_id as i32)));
        if let Some(c) = main {
            out.push(Likely {
                position: cell.position.clone(),
                champion_id: c.champion_id as i32,
                games: c.games,
                of: recent.games,
            });
        }
    }
    out
}

pub fn predict(lobby: &Lobby, cells: &[Cell], taken: &HashSet<i32>) -> Vec<Ally> {
    likely(lobby, cells, taken)
        .into_iter()
        .map(|l| Ally {
            position: l.position,
            champion_id: l.champion_id,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::features::lobby_reveal::service::Player;
    use crate::application::features::lobby_reveal::stats::{ChampionPlays, Recent};

    fn player(puuid: &str, me: bool, role: &str, champs: &[(i64, u32)]) -> Player {
        Player {
            puuid: puuid.into(),
            game_name: puuid.into(),
            tag_line: "EUW".into(),
            is_me: me,
            loaded: true,
            rank: None,
            recent: Some(Recent {
                games: 20,
                roles: vec![(role.into(), 15)],
                champions: champs
                    .iter()
                    .map(|&(champion_id, games)| ChampionPlays {
                        champion_id,
                        games,
                        wins: 0,
                    })
                    .collect(),
                ..Recent::default()
            }),
            error: None,
            position: None,
            position_sure: false,
            ids: Vec::new(),
        }
    }

    fn lobby(players: Vec<Player>) -> Lobby {
        Lobby {
            region: "euw".into(),
            active: true,
            at: 0,
            players,
        }
    }

    fn cell(position: &str, puuid: &str) -> Cell {
        Cell {
            position: position.into(),
            puuid: puuid.into(),
        }
    }

    #[test]
    fn guesses_by_role_when_names_are_hidden() {
        let l = lobby(vec![
            player("me", true, "BOTTOM", &[(21, 10)]),
            player("sup", false, "UTILITY", &[(89, 8), (412, 4)]),
            player("jg", false, "JUNGLE", &[(64, 1)]),
        ]);
        let got = predict(
            &l,
            &[cell("utility", ""), cell("jungle", "")],
            &HashSet::new(),
        );
        // Lee Sin played once is no main
        assert_eq!(
            got,
            vec![Ally {
                position: "utility".into(),
                champion_id: 89
            }]
        );
    }

    #[test]
    fn skips_a_taken_main_for_the_next_one() {
        let l = lobby(vec![player("sup", false, "UTILITY", &[(89, 8), (412, 4)])]);
        let got = predict(&l, &[cell("utility", "")], &HashSet::from([89]));
        assert_eq!(got[0].champion_id, 412);
    }

    #[test]
    fn matches_by_puuid_when_shown() {
        let l = lobby(vec![
            player("a", false, "UTILITY", &[(89, 8)]),
            player("b", false, "MIDDLE", &[(103, 6)]),
        ]);
        // b is on support this game, off-role
        let got = predict(&l, &[cell("utility", "b")], &HashSet::new());
        assert_eq!(got[0].champion_id, 103);
    }

    fn slot(position: &str, puuid: &str, champion_id: i32) -> Slot {
        Slot {
            position: position.into(),
            puuid: puuid.into(),
            champion_id,
            ids: Vec::new(),
        }
    }

    fn with_ids<T>(mut x: T, ids: &[&str], set: impl Fn(&mut T) -> &mut Vec<String>) -> T {
        set(&mut x).extend(ids.iter().map(|s| s.to_string()));
        x
    }

    #[test]
    fn a_shared_id_places_a_player_for_sure_against_their_role() {
        let l = lobby(vec![
            // a support main, but the alias says they're in jungle
            with_ids(player("a", false, "UTILITY", &[(89, 8)]), &["gromp"], |p| {
                &mut p.ids
            }),
            player("b", false, "UTILITY", &[(412, 6)]),
        ]);
        let got = assign(
            &l,
            &[
                with_ids(slot("jungle", "", 0), &["gromp", "obf-1"], |s| &mut s.ids),
                with_ids(slot("utility", "", 0), &["krug", "obf-2"], |s| &mut s.ids),
            ],
        );
        assert_eq!(got["a"], ("jungle".into(), true));
        assert_eq!(got["b"], ("utility".into(), false));
    }

    #[test]
    fn an_id_shared_by_two_slots_is_ignored() {
        let l = lobby(vec![with_ids(
            player("a", false, "UTILITY", &[(89, 8)]),
            &["championselect"],
            |p| &mut p.ids,
        )]);
        let got = assign(
            &l,
            &[
                with_ids(slot("jungle", "", 0), &["championselect"], |s| &mut s.ids),
                with_ids(slot("utility", "", 0), &["championselect"], |s| &mut s.ids),
            ],
        );
        // falls back to the guess by role
        assert_eq!(got["a"], ("utility".into(), false));
    }

    #[test]
    fn a_player_linked_to_two_slots_is_left_to_the_guess() {
        let l = lobby(vec![with_ids(
            player("a", false, "UTILITY", &[(89, 8)]),
            &["x-one", "x-two"],
            |p| &mut p.ids,
        )]);
        let got = assign(
            &l,
            &[
                with_ids(slot("jungle", "", 0), &["x-one"], |s| &mut s.ids),
                with_ids(slot("utility", "", 0), &["x-two"], |s| &mut s.ids),
            ],
        );
        assert_eq!(got["a"], ("utility".into(), false));
    }

    #[test]
    fn leaf_ids_take_strings_addresses_and_numbers() {
        let mut out = Vec::new();
        leaf_ids(
            &serde_json::json!({
                "name": "Gromp", "pid": "abc123@champ-select.eu1.pvp.net",
                "summonerId": 0, "obfuscatedSummonerId": 6756455908329_i64, "muted": false, "x": "ab"
            }),
            &mut out,
        );
        out.sort();
        assert_eq!(
            out,
            vec![
                "6756455908329",
                "abc123",
                "abc123@champ-select.eu1.pvp.net",
                "gromp"
            ]
        );
    }

    #[test]
    fn assigns_slots_by_champion_then_role() {
        let l = lobby(vec![
            player("me", true, "BOTTOM", &[(18, 10)]),
            // a support main who is in jungle this game: their champion gives it away
            player("a", false, "UTILITY", &[(89, 8), (50, 3)]),
            player("b", false, "UTILITY", &[(412, 6)]),
            player("c", false, "MIDDLE", &[(4, 6)]),
        ]);
        let got = assign(
            &l,
            &[
                slot("bottom", "me", 18),
                slot("jungle", "", 50),
                slot("utility", "", 0),
                slot("middle", "", 0),
            ],
        );
        assert_eq!(got["me"], ("bottom".into(), true));
        assert_eq!(got["a"], ("jungle".into(), true));
        assert_eq!(got["b"], ("utility".into(), false));
        assert_eq!(got["c"], ("middle".into(), false));
    }

    #[test]
    fn two_mains_of_one_role_are_no_guess() {
        let l = lobby(vec![
            player("a", false, "UTILITY", &[(89, 8)]),
            player("b", false, "UTILITY", &[(412, 6)]),
        ]);
        assert!(predict(&l, &[cell("utility", "")], &HashSet::new()).is_empty());
    }
}
