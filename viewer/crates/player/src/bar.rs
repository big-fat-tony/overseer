//! What stands on the followed player's own bar besides the numbers: abilities they have too little mana for, and the effects that last on them.
//! The rules are those of the in-game review.
use crate::more::team_of;
use crate::Replay;
use ovr_format::*;
use std::cmp::Reverse;

/// The abilities' costs are whole numbers, what is left of the mana is cut off to one: half of one is no lack.
const ROUNDING: f64 = 0.5;
/// So long before and after its beginning (ms) the size of a shield is looked at: an effect that brought one is a shield.
const ROSE: Ms = 200;
/// Effects of one kind that lasted this much shorter than the longest (ms) ran out as well.
const RAN_OUT: Ms = 300;

/// Summoner spells that stay on somebody: the effect's name, the spell's picture in Data Dragon, its name.
const SPELLS: [(&str, &str, &str); 4] = [
    ("summonerdot", "SummonerDot.png", "Ignite"),
    ("summonerexhaustdebuff", "SummonerExhaust.png", "Exhaust"),
    ("summonerhaste", "SummonerHaste.png", "Ghost"),
    (BARRIER, "SummonerBarrier.png", "Barrier"),
];
const BARRIER: &str = "summonerbarrier";
/// The pictures of the other summoner spells, by the name on the bar.
const PICTURES: [(&str, &str); 3] = [("Heal", "SummonerHeal.png"), ("Cleanse", "SummonerBoost.png"), ("Teleport", "SummonerTeleport.png")];
/// What monsters leave: on the bar in short, and its name.
const BOONS: [(Boon, &str, &str); 4] =
    [(Boon::Red, "Red", "Red buff"), (Boon::Blue, "Blue", "Blue buff"), (Boon::Baron, "Baron", "Hand of Baron"), (Boon::Elder, "Elder", "Elder Dragon's buff")];
/// These come from elsewhere: `BOONS` for all ten and with their time, and the page has a bar of its own for a recall.
const ELSEWHERE: [&str; 5] = ["Red buff", "Blue buff", "Hand of Baron", "Elder Dragon", "Recall"];

/// One effect on the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnBar {
    pub words: String,
    /// "SummonerDot.png"; None: there is none
    pub picture: Option<&'static str>,
    /// Whose it is. None: not known, or not seen.
    pub by: Option<u8>,
    /// It comes from no champion: Baron, a tower, a monster.
    pub unit: bool,
    /// What a monster left.
    pub boon: Option<Boon>,
    /// It harms them.
    pub bad: bool,
    pub since: Ms,
    /// How many of it. 1 too where it is not known.
    pub count: u16,
    /// What is left of it if nobody ends it before. None: not known how long it lasts.
    pub left: Option<Ms>,
}

impl OnBar {
    /// Its name where there is room: "Red buff", "Conqueror x7"
    pub fn long(&self) -> String {
        let name = BOONS.iter().find(|b| Some(b.0) == self.boon).map_or(self.words.as_str(), |b| b.2);
        if self.count > 1 {
            format!("{name} x{}", self.count)
        } else {
            name.into()
        }
    }
}

/// How many of these stand in one row, the first first. `widths`: with the gap behind each. Where not all do, there is room for "+3" (`more`).
pub fn fit(widths: &[f64], room: f64, more: f64) -> usize {
    if widths.iter().sum::<f64>() <= room {
        return widths.len();
    }
    let mut used = more;
    widths
        .iter()
        .take_while(|w| {
            used += *w;
            used <= room
        })
        .count()
}

/// Is an ability's cost paid from the bar below the health? `cost_type`: Data Dragon's words behind the number, `bar`: the champion's `partype`.
/// Fury, health, charges and what is paid by the second are not: their numbers there are not what a press takes.
pub fn paid_from_bar(cost_type: &str, bar: &str) -> bool {
    let unit = cost_type.trim();
    ["Mana", "Energy"].contains(&bar) && (unit == bar || unit == "{{ abilityresourcename }}")
}

const SHIELD: &str = "Shield";
/// Who has one of these cannot do as they like: it comes before everything else that harms.
const HELD: [&str; 14] = [
    "Stunned",
    "Suppressed",
    "Knocked up",
    "Knocked back",
    "Asleep",
    "Charmed",
    "Feared",
    "Taunted",
    "Berserk",
    "Polymorphed",
    "Rooted",
    "Silenced",
    "Disarmed",
    "Grounded",
];
fn unit(who: Option<Who>) -> bool {
    who.is_some_and(|w| w as usize >= PLAYERS)
}
fn player(who: Option<Who>) -> Option<u8> {
    who.and_then(|w| u8::try_from(w).ok()).filter(|p| usize::from(*p) < PLAYERS)
}

impl Replay {
    /// Would champion `h` press this ability (0-3) now if there were enough mana for it? `cost`: at its rank, as in Data Dragon.
    /// False too where it is not sure: another shape has other abilities, and a second press costs something else.
    pub fn too_little(&self, team: Option<Team>, h: u8, slot: u8, t: Ms, cost: f64) -> bool {
        let Some(c) = self.champions(t.into()).into_iter().find(|c| c.player == h && !c.dead && self.seen_by(team, c, t)) else { return false };
        let shaped = self.champion_part(h, t).is_none_or(|c| c.forms.iter().any(|f| f.0 <= t && t < f.1));
        c.mana.is_some_and(|m| f64::from(m) + ROUNDING < cost) && !shaped && self.waits_for_nothing(team, h, slot, t)
    }
    /// Neither a cooldown runs nor is there a second press: a cast that no cooldown followed yet.
    /// Of an enemy only after a use that was seen: any other mark would tell of one that was not.
    fn waits_for_nothing(&self, team: Option<Team>, h: u8, slot: u8, t: Ms) -> bool {
        if team.is_some_and(|x| x != team_of(h)) {
            return self.known_wait(h, slot, t, true) && self.waiting(team, h, slot, t).is_none();
        }
        let all = self.tables().and_then(|x| x.players.get(usize::from(h))).map_or(&[][..], |x| &x.cooldowns);
        let mut own = all[..all.partition_point(|c| c.0 <= t)].iter().filter(|c| c.1 == slot);
        let last = self.last_cast(t.into(), |c| c.by == h && c.slot == slot && !c.stopped);
        own.next_back().map_or(last.is_none(), |c| c.2 <= t && last.is_none_or(|l| l.t <= c.0 + ROSE || l.t + ROSE <= c.0))
    }

    /// The effects on champion `h`, as its own player knows them, and as far as `team` sees them, the most important first: what holds them, what harms else, what monsters
    /// left, then what is about to end, then the newest. The file's own player has all of them (`own`), in newer files; the others only summoner spells and shields.
    pub fn on_bar(&self, team: Option<Team>, h: u8, t: Ms) -> Vec<OnBar> {
        if self.champions(t.into()).iter().any(|c| c.player == h && c.dead) {
            return vec![];
        }
        let mut out = self.spells_and_shields(team, h, t);
        if let Some(own) = self.own(team, h, t) {
            let few = std::mem::take(&mut out);
            for e in own.effects.into_iter().filter(|e| e.blocks != Some(false) && !ELSEWHERE.contains(&e.name)) {
                let by = player(e.by);
                // (what the game does not say of a summoner spell is known from the others of this game)
                let same = few.iter().find(|f| f.words == e.name && f.by == by);
                let left = e.said.map_or(same.and_then(|f| f.left), |s| s.until.and_then(|u| u.checked_sub(t)).filter(|ms| *ms > 0));
                let picture = SPELLS.iter().map(|s| (s.2, s.1)).chain(PICTURES).find(|p| p.0 == e.name).map(|p| p.1);
                out.push(OnBar {
                    words: e.name.into(),
                    picture,
                    by,
                    unit: unit(e.by),
                    boon: None,
                    bad: !e.good,
                    since: e.since,
                    count: e.said.map_or(1, |s| s.count),
                    left,
                });
            }
            // a shield without a name of its own, if that player has no other there
            let named: Vec<Option<u8>> =
                self.own(team, h, t).into_iter().flat_map(|b| b.effects).filter(|e| e.blocks == Some(true)).map(|e| player(e.by)).collect();
            out.extend(few.into_iter().filter(|f| f.words == SHIELD && !named.contains(&f.by)));
        }
        // (one out of sight may have lost it)
        for b in BOONS.iter().filter(|_| self.known_at(team, h, t) == t) {
            if let Some(left) = self.boons(h, t).filter(|x| x.0 == b.0).map(|x| x.1).max() {
                out.push(OnBar { words: b.1.into(), picture: None, by: None, unit: true, boon: Some(b.0), bad: false, since: t, count: 1, left: Some(left) });
            }
        }
        out.sort_by_key(|o| (!o.bad, !HELD.contains(&o.words.as_str()), o.boon.is_none(), o.left.is_none(), o.left, Reverse(o.since)));
        out
    }
    /// What there is of all ten: the four summoner spells, and each shield of one player once.
    fn spells_and_shields(&self, team: Option<Team>, h: u8, t: Ms) -> Vec<OnBar> {
        let mine = team_of(h);
        let mut out: Vec<OnBar> = vec![];
        for l in self.lasting(team.or(Some(mine)), h, t) {
            let spell = SPELLS.iter().find(|s| s.0 == l.name);
            if spell.is_none() && !(l.name.contains("shield") && self.is_shield(h, l.since, t)) {
                continue;
            }
            let by = player(l.by);
            let left = spell.and_then(|_| self.lasts(l.name)).and_then(|ms| (l.since + ms).checked_sub(t)).filter(|ms| *ms > 0);
            let new = OnBar {
                words: spell.map_or(SHIELD, |s| s.2).into(),
                picture: spell.map(|s| s.1),
                by,
                unit: unit(l.by),
                boon: None,
                bad: by.is_some_and(|p| team_of(p) != mine),
                since: l.since,
                count: 1,
                left,
            };
            match out.iter_mut().find(|o| (&o.words, o.by) == (&new.words, new.by)) {
                Some(o) => o.left = o.left.max(new.left),
                None => out.push(new),
            }
        }
        out
    }
    /// Did a shield come with what began at `since`, and is there still one? (Many effects are called shield that take no damage.)
    fn is_shield(&self, h: u8, since: Ms, t: Ms) -> bool {
        let size = |t: Ms| self.champions(t.into()).iter().find(|c| c.player == h).and_then(|c| c.shield).unwrap_or(0);
        size(t) > 0 && (size((since + ROSE).min(t)) > size(since.saturating_sub(ROSE)))
    }
    /// How long an effect of this name lasts that nobody ends: the longest of this game, if another one lasted as long.
    fn lasts(&self, name: &str) -> Option<Ms> {
        let i = self.lasting_names().iter().position(|n| n == name)?;
        full(self.all_lasting().filter(|e| usize::from(e.name) == i).map(|e| e.t1 - e.t).collect())
    }
}
/// One alone at the top was put on anew before it ran out: then it is the next below, but only if at least three lasted that long, and no other length is as
/// frequent. Those that were cut short lie anywhere.
fn full(mut all: Vec<Ms>) -> Option<Ms> {
    all.sort_unstable();
    // (first, how many): those that end at most so long before the k-th
    let near = |k: usize| {
        let from = all.partition_point(|ms| ms + RAN_OUT < all[k]);
        (from, k + 1 - from)
    };
    let top = near(all.len().checked_sub(1)?);
    let (from, _) = if top.1 > 1 {
        top
    } else {
        let next = near(all.len().checked_sub(2)?);
        (next.1 > 2 && (0..next.0).all(|k| near(k).1 < next.1)).then_some(next)?
    };
    // (it is gone a moment after its time: the game's times are halves of a second)
    Some(all[from] / 500 * 500)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Player 0 has 100 mana, from 20 s on 30, and is in another shape from 28 s to 29 s. Q was cast at 10 s, W at 25 s: that one waits for its second press.
    fn game() -> Replay {
        let e = |t, t1, name, by| Effect { t, t1, name, by };
        let mut on = vec![vec![]; 10];
        // (by 6, whom blue does not see before 10 s)
        on[0] = vec![
            e(9000, 12_000, 0, Some(6)),
            e(12_000, 17_100, 0, Some(6)),
            e(13_000, 15_500, 1, Some(1)),
            e(13_100, 15_500, 1, Some(1)),
            e(14_000, 30_000, 2, Some(0)),
            // (it came with the shield and is none)
            e(13_000, 15_500, 4, Some(2)),
        ];
        on[3] = vec![e(1000, 6200, 0, Some(5)), e(2000, 12_100, 3, Some(3))];
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[0].mana = Steps::new([(0, 100), (20_000, 30)]);
        champions[0].shield = Steps::new([(0, 0), (13_000, 80), (16_000, 0)]);
        champions[0].forms = vec![(28_000, 29_000, "other".into())];
        champions[6].seen = vec![(10_000, 30_000)];
        champions[6].mana = Steps::new([(0, 30)]);
        let cast = |t, slot| Cast { t, by: 0, slot, aim: None, target: None, stopped: false, spell: String::new(), windup: 0, total: 0, until: None };
        let s = Segment { champions, casts: vec![cast(10_000, 0), cast(25_000, 1)], ..Default::default() };
        let mut players = vec![PlayerTable::default(); 10];
        players[0].cooldowns = vec![(10_000, 0, 22_000)];
        let meta = Meta { end: 60_000, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        let f = write(&meta, &Tables { players, ..Default::default() }, None, None, &[s]);
        let names = ["summonerdot", "someshield", "shieldthatblocksnothing", "summonerhaste", "haste"].map(String::from).to_vec();
        r.push(&with_lasting(f, &Lasting { names, on })).unwrap();
        r
    }
    #[test]
    fn too_little_mana_for_an_ability_that_is_ready() {
        let r = game();
        let at = |slot, t, cost| r.too_little(None, 0, slot, t, cost);
        assert_eq!([(19_000, 40.), (23_000, 30.), (23_000, 31.)].map(|(t, c)| at(2, t, c)), [false, false, true]);
        assert_eq!([21_000, 23_000].map(|t| at(0, t, 40.)), [false, true], "not while its cooldown runs");
        assert_eq!([24_000, 26_000].map(|t| at(1, t, 40.)), [true, false], "a second press may cost nothing");
        assert!(!at(2, 28_500, 40.), "another shape has other abilities");
        assert!(!r.too_little(Some(Team::Red), 0, 2, 23_000, 40.), "nobody of red sees them");
        assert_eq!([Team::Red, Team::Blue].map(|x| r.too_little(Some(x), 6, 2, 23_000, 40.)), [true, false], "blue never saw it used: it may be waiting");
    }
    #[test]
    fn only_mana_and_energy_that_a_press_takes() {
        for (unit, bar, paid) in [
            (" {{ abilityresourcename }}", "Mana", true),
            (" Mana", "Mana", true),
            (" {{ abilityresourcename }}", "Energy", true),
            (" {{ abilityresourcename }}", "Fury", false),
            (" Mana per second", "Mana", false),
            ("% Max Health, {{ cost }} Mana", "Mana", false),
            ("No Cost", "Mana", false),
            ("", "", false),
        ] {
            assert_eq!(paid_from_bar(unit, bar), paid, "{unit} of {bar}");
        }
    }
    #[test]
    fn how_long_one_lasts_that_nobody_ends() {
        assert_eq!(full(vec![5040, 230, 5250]), Some(5000));
        assert_eq!(full(vec![7220, 5040, 5250, 3570, 5210, 230]), Some(5000), "one was put on anew");
        assert_eq!(full(vec![5040, 3100, 3300]), None, "two that were cut short say nothing");
        assert_eq!(full(vec![5040, 3300, 3200, 3100, 900, 800, 700]), None, "nor do three, if others lie as close");
        assert_eq!([full(vec![5040]), full(vec![])], [None, None]);
    }
    #[test]
    fn baron_is_not_somebody_out_of_sight() {
        let mut r = game();
        let e = |t, by| ovr_format::OnBar { t, t1: 17_000, kind: 0, by, said: vec![], blocks: None };
        let kinds = vec![Kind { name: "Baron's Gaze".into(), good: false }];
        r.own = Some((Own { kinds, on: vec![e(12_000, Some(4000)), e(13_000, None)], ..Default::default() }, vec![]));
        assert_eq!(
            r.on_bar(None, 0, 14_500).iter().filter(|o| o.bad && o.words != "Ignite").map(|o| (o.by, o.unit)).collect::<Vec<_>>(),
            [(None, false), (None, true)]
        );
    }
    #[test]
    fn what_holds_comes_first_then_harm_then_what_monsters_left() {
        let mut r = game();
        let kind = |name: &str, good| Kind { name: name.into(), good };
        let e = |t, kind, until| ovr_format::OnBar { t, t1: 17_000, kind, by: Some(6), said: vec![Said { t, until, count: 1 }], blocks: None };
        let kinds = vec![kind("Slowed", false), kind("Stunned", false), kind("Lich Bane", true)];
        r.own = Some((Own { kinds, on: vec![e(13_900, 2, Some(14_600)), e(14_000, 0, Some(14_700)), e(14_000, 1, None)], ..Default::default() }, vec![]));
        r.shown = Some(Shown { boons: vec![(1000, 90_000, 90_000, 0, Boon::Red), (1000, 90_000, 90_000, 0, Boon::Blue)], ..Default::default() });
        let all = r.on_bar(None, 0, 14_500);
        assert_eq!(all.iter().map(|o| o.words.as_str()).collect::<Vec<_>>(), ["Stunned", "Slowed", "Red", "Blue", "Lich Bane", "Shield"]);
        assert_eq!((all[2].long().as_str(), all[2].left), ("Red buff", Some(75_500)));
    }
    #[test]
    fn one_row_and_the_rest_as_a_number() {
        let w = [50., 40., 30.];
        assert_eq!([120., 119., 110., 109., 69., 10.].map(|room| fit(&w, room, 20.)), [3, 2, 2, 1, 0, 0]);
        assert_eq!(fit(&[], 0., 20.), 0);
    }
    #[test]
    fn effects_with_whom_they_are_from_and_what_is_left() {
        let r = game();
        let at = |t| r.on_bar(None, 0, t).into_iter().map(|o| (o.words, o.by, o.bad, o.left)).collect::<Vec<_>>();
        let is = |all: &[(&str, Option<u8>, bool, Option<Ms>)]| all.iter().map(|x| (x.0.to_string(), x.1, x.2, x.3)).collect::<Vec<_>>();
        // (5.1 and 5.2 s ran out; blue did not see who it was at 9 s)
        assert_eq!(at(11_000), is(&[("Ignite", None, false, Some(3000))]));
        assert_eq!(
            at(14_500),
            is(&[("Ignite", Some(6), true, Some(2500)), ("Shield", Some(1), false, None)]),
            "two shields of one player are one, the third is none"
        );
        assert_eq!(at(17_050), is(&[("Ignite", Some(6), true, None)]));
        assert_eq!(
            r.on_bar(None, 3, 3000).iter().map(|o| (o.words.as_str(), o.left)).collect::<Vec<_>>(),
            [("Ignite", Some(3000)), ("Ghost", None)],
            "one Ghost alone may have been cut short"
        );
        assert!(r.on_bar(Some(Team::Red), 0, 14_500).is_empty(), "red does not see them");
    }
    /// Player 0 is the file's own. The game says of the slow when it ends, of Ignite nothing.
    #[test]
    fn the_own_player_has_all_effects_and_nothing_twice() {
        let mut r = game();
        let kind = |name: &str, good| Kind { name: name.into(), good };
        let kinds = vec![
            kind("Ignite", false),
            kind("Slowed", false),
            kind("Ocean Drake", true),
            kind("Red buff", true),
            kind("Eclipse", true),
            kind("Conqueror", true),
            kind("Stunned", false),
        ];
        let e = |t, kind, by, said, blocks| ovr_format::OnBar { t, t1: 17_000, kind, by, said, blocks };
        let said = |until, count| vec![Said { t: 14_000, until, count }];
        let own = Own {
            kinds,
            on: vec![
                e(1000, 2, None, vec![], None),
                e(2000, 3, None, vec![], None),
                e(12_000, 0, Some(6), vec![], None),
                e(13_000, 4, Some(0), vec![], Some(false)),
                e(14_000, 1, Some(6), said(Some(15_000), 1), None),
                e(14_000, 5, Some(0), said(None, 7), None),
                e(14_100, 6, Some(6), vec![], None),
            ],
            ..Default::default()
        };
        r.own = Some((own, vec![]));
        let all: Vec<_> = r.on_bar(None, 0, 14_500).into_iter().map(|o| (o.words, o.bad, o.count, o.left)).collect();
        let is = |w: &str, bad, count, left| (w.to_string(), bad, count, left);
        let shield = is("Shield", false, 1, None);
        assert_eq!(
            all,
            [
                is("Stunned", true, 1, None),
                is("Slowed", true, 1, Some(500)),
                is("Ignite", true, 1, Some(2500)),
                is("Conqueror", false, 7, None),
                shield,
                is("Ocean Drake", false, 1, None)
            ]
        );
        assert_eq!(r.on_bar(None, 3, 3000).len(), 2, "the others as before");
    }
}
