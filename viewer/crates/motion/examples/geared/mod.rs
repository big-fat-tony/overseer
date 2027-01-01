//! What items and runes do on a champion, which items were used, and how large somebody is: a team knows of each only what it saw. Asked as the page may ask for
//! it, one row for each: potions, items, runes, Zhonya's, items used, size, and what they carry from monsters.
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::stage::Stage;
use std::collections::BTreeMap;

pub const KIND: &str = "items and runes";
/// So far back the page asks at most for items that were used (ms).
const BACK: Ms = 4000;
/// What happens in the dark happens so much later, or for so much longer (ms).
const LATER: Ms = 2300;
const POTIONS: [&str; 7] = ["item2003", "item2010", "itemcrystalflask", "elixir", "2151", "2152", "potion"];
const RUNES: [&str; 16] = [
    "conqueror",
    "grasp",
    "presstheattack",
    "hailofblades",
    "veteranaftershock",
    "phaserush",
    "firststrike",
    "lethaltempo",
    "fleetfootwork",
    "boneplating",
    "guardian",
    "glacialaugment",
    "deathfire",
    "nimbuscloak",
    "perk",
    "darkharvest",
];
const ROWS: [&str; 7] = ["potions", "items", "runes", "zhonyas", "used", "size", "carried"];

const BOONS: [Boon; 4] = [Boon::Red, Boon::Blue, Boon::Baron, Boon::Elder];
const PAST: &str = "past";

/// Which of [`ROWS`] tells of what has this name in the game.
fn row(name: &str) -> &'static str {
    match () {
        _ if name.starts_with("zhonya") => "zhonyas",
        _ if POTIONS.iter().any(|p| name.starts_with(p)) => "potions",
        _ if RUNES.iter().any(|p| name.starts_with(p)) => "runes",
        _ => "items",
    }
}
/// As a control: GEAR=potions (or another of [`ROWS`]): that one is asked as if everything were in sight, so it has to differ. GEAR=all: each of them.
/// GEAR=past: only who is in sight now is asked for, but also for the items they used before the team saw them.
fn leaks(row: &str) -> bool {
    static PLANTED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let said = PLANTED.get_or_init(|| {
        std::env::var("GEAR").ok().inspect(|x| assert!(x == "all" || x == PAST || ROWS.contains(&x.as_str()), "GEAR: one of {ROWS:?}, {PAST} or all"))
    });
    said.as_ref().is_some_and(|x| x == "all" || x == row)
}
pub fn planted() -> bool {
    leaks(PAST) || ROWS.iter().any(|r| leaks(r))
}
/// `s`: the picture, for whose champions the page asks how large they are.
pub fn said(r: &Replay, team: Team, t: Ms, s: &Stage) -> Vec<(&'static str, String)> {
    let eyes = |row: &str| (!leaks(row)).then_some(team);
    let on = |row_: &'static str| {
        let of = (0..PLAYERS as u8).flat_map(|h| r.gear(eyes(row_), h, t).into_iter().filter(|g| row(g.0.name) == row_).map(move |g| format!("{h} {g:?}")));
        // (whoever stands still for Zhonya's is told by its use, too)
        let uses = r.used(eyes(row_), t, BACK).into_iter().filter(|u| row_ == "zhonyas" && row(u.0) == row_).map(|u| format!("{u:?}"));
        of.chain(uses).collect::<Vec<_>>().join("\n")
    };
    let now = |u: &(&str, Used)| !leaks(PAST) || r.visible_to(Some(team), u.1.by.into(), t.into());
    let used = r
        .used(eyes("used").filter(|_| !leaks(PAST)), t, BACK)
        .into_iter()
        .filter(now)
        .filter(|u| row(u.0) != "zhonyas")
        .map(|u| format!("{u:?}"))
        .collect::<Vec<_>>()
        .join("\n");
    let drawn = |h: &u8| leaks("size") || s.actors.iter().any(|a| a.id == Who::from(*h));
    let size = (0..PLAYERS as u8).filter(drawn).map(|h| (h, r.grown(h, t))).filter(|x| x.1 != 1.).map(|x| format!("{x:?}")).collect::<Vec<_>>().join("\n");
    // (as the page draws it: on those in the picture)
    let there = |h: &u8| leaks("carried") || s.actors.iter().any(|a| a.id == Who::from(*h));
    let carried = (0..PLAYERS as u8)
        .filter(there)
        .flat_map(|h| BOONS.map(|b| (h, b, r.boon_since(h, t, b))))
        .filter(|x| x.2.is_some())
        .map(|x| format!("{x:?}"))
        .collect::<Vec<_>>()
        .join("\n");
    vec![
        ("gear: potions", on("potions")),
        ("gear: items", on("items")),
        ("gear: runes", on("runes")),
        ("gear: Zhonya's", on("zhonyas")),
        ("gear: items used", used),
        ("gear: size", size),
        ("gear: carried from monsters", carried),
    ]
}
/// What Press the Attack piles up on somebody, and what whoever has the rune gets as it bursts, at most so long after (ms).
const BURSTS: (&str, &str, Ms) = ("presstheattackstack", "presstheattack/goes off", 40);
/// Who got theirs, and when, for a burst on somebody `sees` says is seen: it is on them, so the team knows of it wherever it came from. Without it the changed
/// game would have what piled up end with no burst, which never is.
fn seen_bursts(g: &Gear, sees: &dyn Fn(Who, Ms) -> bool) -> Vec<(usize, Ms)> {
    let named = |e: &&Worn, n: &str| g.names.get(usize::from(e.name)).is_some_and(|x| x == n);
    let each = || g.on.iter().enumerate().flat_map(|(h, on)| on.iter().map(move |e| (h, e)));
    let ends: Vec<(Who, Ms)> =
        each().filter(|(h, e)| named(e, BURSTS.0) && sees(*h as Who, e.t + e.lasts)).filter_map(|(_, e)| Some((e.by?, e.t + e.lasts))).collect();
    let got = each().filter(|(_, e)| named(e, BURSTS.1));
    got.filter(|(h, e)| ends.iter().any(|x| x.0 == *h as Who && x.1.abs_diff(e.t) <= BURSTS.2)).map(|(h, e)| (h, e.t)).collect()
}
#[test]
fn only_a_burst_on_somebody_seen_is_known_from_the_dark() {
    let worn = |t, lasts, name, by| Worn { t, lasts, name, by, counts: vec![] };
    let mut on = vec![vec![]; PLAYERS];
    (on[0], on[1]) = (vec![worn(1000, 500, 0, Some(6))], vec![worn(3000, 500, 0, Some(6))]);
    on[6] = vec![worn(1510, 5000, 1, None), worn(2500, 5000, 1, None), worn(3500, 5000, 1, None)];
    let g = Gear { names: vec![BURSTS.0.into(), BURSTS.1.into()], on, ..Default::default() };
    assert_eq!(seen_bursts(&g, &|w, _| w == 0), [(6, 1510)], "not one on somebody unseen, nor one without anything piled up");
}
/// What the enemies did while `team` did not see them was something else: who is out of sight has everything on that there is in this game, and is larger;
/// what came and went in the dark never was, or ended at another time; items used in the dark were others, and whoever was met there stood elsewhere. Gives how
/// much of it there is.
pub fn elsewhere(r: &Replay, team: Team, t: Ms, more: &mut [Section]) -> usize {
    let foe = |h: usize| (h < 5) != (team == Team::Blue);
    let sees = |w: Who, t: Ms| r.visible_to(Some(team), w, t.into());
    let mut n = 0;
    for s in more {
        let Section::Gear(g) = s else { continue };
        let names = g.names.len() as u16;
        let bursts = seen_bursts(g, &sees);
        for h in 0..PLAYERS {
            let Some(on) = g.on.get_mut(h) else { continue };
            let since = r.last_sight(h as u8, t).unwrap_or(0);
            if foe(h) && !sees(h as Who, t) {
                if since + 2 * PLACE_MS >= t {
                    continue;
                }
                n += 1;
                for e in on.iter_mut().filter(|e| e.t + e.lasts > since && !bursts.contains(&(h, e.t))) {
                    *(if e.t > since { &mut e.t } else { &mut e.lasts }) += LATER;
                }
                on.extend((0..names).map(|name| Worn { t: since + 1, lasts: t - since + 5000, name, by: Some(h as Who), counts: vec![(0, 7)] }));
                on.sort_by_key(|e| e.t);
                if let Some(size) = g.size.get_mut(h) {
                    let before = size.rows().into_iter().filter(|x| x.0 <= since);
                    *size = Steps::new(before.chain([(since + 1, 1777)]).collect::<Vec<_>>());
                }
                continue;
            }
            if foe(h) {
                let dark = |e: &Worn| e.t + e.lasts <= t && !sees(h as Who, e.t + e.lasts);
                let all = on.len();
                on.retain(|e| !(dark(e) && !sees(h as Who, e.t)));
                n += all - on.len();
                for e in on.iter_mut().filter(|e| dark(e)) {
                    let end = e.t + e.lasts;
                    let lit = (end..t.min(end + LATER)).step_by(PLACE_MS as usize).find(|x| sees(h as Who, *x)).unwrap_or(t.min(end + LATER));
                    e.lasts = lit.saturating_sub(PLACE_MS).max(end) - e.t;
                    n += 1;
                }
            }
            // (whose it is, if they were out of sight as it began: but what burst is told by the burst)
            let burst = |e: &Worn| e.by.is_some_and(|w| bursts.iter().any(|b| b.0 == w as usize && b.1.abs_diff(e.t + e.lasts) <= BURSTS.2));
            for e in on.iter_mut().filter(|e| e.t <= t && e.by.is_some_and(|w| !sees(w, e.t)) && !burst(e)) {
                e.by = None;
                n += 1;
            }
        }
        for u in g.uses.iter_mut().filter(|u| u.t <= t) {
            if !sees(u.by.into(), u.t) {
                (u.name, u.target, u.aim) = ((u.name + 1) % names, None, Some([777, 777]));
                n += 1;
            } else if let Some(w) = u.target.filter(|w| !sees(*w, u.t)) {
                // (nor is it known whom it met there, or where)
                let other = (0..PLAYERS as Who).find(|x| *x != w && !sees(*x, u.t));
                (u.target, u.aim) = (other.or(Some(w)), Some([777, 777]));
                n += 1;
            }
        }
    }
    n
}
/// The same of what they carry from monsters: since they were seen last they lost what they had, and have what they had not.
pub fn others_carried(r: &Replay, team: Team, t: Ms, shown: &mut Shown) -> usize {
    let mut n = 0;
    for h in (0..PLAYERS as u8).filter(|h| (*h < 5) != (team == Team::Blue) && !r.visible_to(Some(team), (*h).into(), t.into())) {
        let since = r.last_sight(h, t).unwrap_or(0);
        if since + 2 * PLACE_MS >= t {
            continue;
        }
        let had = BOONS.map(|b| r.boon_since(h, since, b).is_some());
        shown.boons.retain(|b| b.3 != h || b.0 <= since);
        shown.boons.iter_mut().filter(|b| b.3 == h && b.1 > since).for_each(|b| b.1 = since + 1);
        shown.boons.extend(BOONS.iter().zip(had).filter(|x| !x.1).map(|x| (since + 1, t + 5000, t + 9000, h, *x.0)));
        shown.boons.sort_by_key(|b| b.0);
        n += 1;
    }
    n
}
/// Where it is easiest to tell too much, for each of [`ROWS`] by itself: whoever has it on goes out of sight or comes into it, or has it on in the dark; and
/// after an item was used there.
pub fn moments(r: &Replay, shown: Option<&Shown>, more: &[Section]) -> BTreeMap<&'static str, Vec<Ms>> {
    let mut all = BTreeMap::<&'static str, Vec<Ms>>::new();
    let others = |h: usize| Some(if h < 5 { Team::Red } else { Team::Blue });
    for g in more.iter().filter_map(|s| if let Section::Gear(g) = s { Some(g) } else { None }) {
        for (h, e) in g.on.iter().enumerate().flat_map(|(h, on)| on.iter().map(move |e| (h, e))) {
            let seen = |t: Ms| r.visible_to(others(h), h as Who, t.into());
            let out = all.entry(row(&g.names[usize::from(e.name)])).or_default();
            let end = e.t + e.lasts;
            out.extend((e.t..end).step_by(100).filter(|t| seen(*t) != seen(t + 100)).flat_map(|t| [t + 160, t + 500]));
            out.extend([e.t + 160, e.t + e.lasts / 2].into_iter().filter(|t| *t < end && !seen(*t)));
        }
        for u in g.uses.iter().filter(|u| !r.visible_to(others(u.by.into()), u.by.into(), u.t.into())) {
            let name = row(&g.names[usize::from(u.name)]);
            all.entry(if name == "zhonyas" { name } else { "used" }).or_default().extend([160, 1500, 3500].map(|a| u.t + a));
        }
        for (h, s) in g.size.iter().enumerate() {
            let grew = s.rows().into_iter().flat_map(|x| [x.0 + 160, x.0 + 1500]).filter(|t| !r.visible_to(others(h), h as Who, (*t).into()));
            all.entry("size").or_default().extend(grew);
        }
    }
    for b in shown.iter().flat_map(|s| &s.boons) {
        let seen = |t: Ms| r.visible_to(others(b.3.into()), b.3.into(), t.into());
        let out = all.entry("carried").or_default();
        out.extend((b.0..b.1).step_by(100).filter(|t| seen(*t) != seen(t + 100)).flat_map(|t| [t + 160, t + 500]));
        out.extend([b.0 + 160, b.0 + (b.1 - b.0) / 2].into_iter().filter(|t| *t < b.1 && !seen(*t)));
    }
    all.values_mut().for_each(|v| {
        v.sort_unstable();
        v.dedup();
    });
    all
}
