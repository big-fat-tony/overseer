//! What stands on the followed player's own bar besides the numbers: abilities they have too little mana for, and the effects that last on them.
//! The rules are those of the in-game review.
use crate::more::team_of;
use crate::Replay;
use ovr_format::*;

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

/// One effect on the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnBar {
    pub words: &'static str,
    /// "SummonerDot.png"; None: a shield
    pub picture: Option<&'static str>,
    /// Whose it is. None: not known, or not seen.
    pub by: Option<u8>,
    /// From the other team.
    pub foe: bool,
    /// What is left of it if nobody ends it before. None: not known how long it lasts.
    pub left: Option<Ms>,
}

/// Is an ability's cost paid from the bar below the health? `cost_type`: Data Dragon's words behind the number, `bar`: the champion's `partype`.
/// Fury, health, charges and what is paid by the second are not: their numbers there are not what a press takes.
pub fn paid_from_bar(cost_type: &str, bar: &str) -> bool {
    let unit = cost_type.trim();
    ["Mana", "Energy"].contains(&bar) && (unit == bar || unit == "{{ abilityresourcename }}")
}

impl Replay {
    /// Would champion `h` press this ability (0-3) now if there were enough mana for it? `cost`: at its rank, as in Data Dragon.
    /// False too where it is not sure: another shape has other abilities, and a second press costs something else.
    pub fn too_little(&self, team: Option<Team>, h: u8, slot: u8, t: Ms, cost: f64) -> bool {
        let Some(c) = self.champions(t.into()).into_iter().find(|c| c.player == h && !c.dead && self.seen_by(team, c, t)) else { return false };
        let shaped = self.champion_part(h, t).is_none_or(|c| c.forms.iter().any(|f| f.0 <= t && t < f.1));
        c.mana.is_some_and(|m| f64::from(m) + ROUNDING < cost) && !shaped && self.waits_for_nothing(h, slot, t)
    }
    /// Neither a cooldown runs nor is there a second press: a cast that no cooldown followed yet.
    fn waits_for_nothing(&self, h: u8, slot: u8, t: Ms) -> bool {
        let all = self.tables().and_then(|x| x.players.get(usize::from(h))).map_or(&[][..], |x| &x.cooldowns);
        let mut own = all[..all.partition_point(|c| c.0 <= t)].iter().filter(|c| c.1 == slot);
        let last = self.last_cast(t.into(), |c| c.by == h && c.slot == slot && !c.stopped);
        own.next_back().map_or(last.is_none(), |c| c.2 <= t && last.is_none_or(|l| l.t <= c.0 + ROSE || l.t + ROSE <= c.0))
    }

    /// The effects on champion `h`, as its own player knows them, and as far as `team` sees them. Each shield of one player once.
    pub fn on_bar(&self, team: Option<Team>, h: u8, t: Ms) -> Vec<OnBar> {
        let mine = team_of(h);
        if self.champions(t.into()).iter().any(|c| c.player == h && c.dead) {
            return vec![];
        }
        let mut out: Vec<OnBar> = vec![];
        for l in self.lasting(team.or(Some(mine)), h, t) {
            let spell = SPELLS.iter().find(|s| s.0 == l.name);
            if spell.is_none() && !self.is_shield(h, l.since, t) {
                continue;
            }
            let by = l.by.and_then(|w| u8::try_from(w).ok()).filter(|p| usize::from(*p) < PLAYERS);
            let left = spell.and_then(|_| self.lasts(l.name)).and_then(|ms| (l.since + ms).checked_sub(t)).filter(|ms| *ms > 0);
            let new = OnBar { words: spell.map_or("Shield", |s| s.2), picture: spell.map(|s| s.1), by, foe: by.is_some_and(|p| team_of(p) != mine), left };
            match out.iter_mut().find(|o| (o.words, o.by) == (new.words, new.by)) {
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
        let mut all: Vec<Ms> = self.all_lasting().filter(|e| usize::from(e.name) == i).map(|e| e.t1 - e.t).collect();
        all.sort_unstable();
        let most = *all.last()?;
        let ran_out = &all[all.partition_point(|ms| ms + RAN_OUT < most)..];
        // (it is gone a moment after its time: the game's times are halves of a second)
        (ran_out.len() > 1).then(|| ran_out[0] / 500 * 500)
    }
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
        ];
        on[3] = vec![e(1000, 6200, 0, Some(5)), e(2000, 12_100, 3, Some(3))];
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[0].mana = Steps::new([(0, 100), (20_000, 30)]);
        champions[0].shield = Steps::new([(0, 0), (13_000, 80), (16_000, 0)]);
        champions[0].forms = vec![(28_000, 29_000, "other".into())];
        champions[6].seen = vec![(10_000, 30_000)];
        let cast = |t, slot| Cast { t, by: 0, slot, aim: None, target: None, stopped: false, spell: String::new(), windup: 0, total: 0, until: None };
        let s = Segment { champions, casts: vec![cast(10_000, 0), cast(25_000, 1)], ..Default::default() };
        let mut players = vec![PlayerTable::default(); 10];
        players[0].cooldowns = vec![(10_000, 0, 22_000)];
        let meta = Meta { end: 60_000, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        let f = write(&meta, &Tables { players, ..Default::default() }, None, None, &[s]);
        let names = ["summonerdot", "someshield", "shieldthatblocksnothing", "summonerhaste"].map(String::from).to_vec();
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
    fn effects_with_whom_they_are_from_and_what_is_left() {
        let r = game();
        let at = |t| r.on_bar(None, 0, t).into_iter().map(|o| (o.words, o.by, o.foe, o.left)).collect::<Vec<_>>();
        // (5.1 and 5.2 s ran out; blue did not see who it was at 9 s)
        assert_eq!(at(11_000), [("Ignite", None, false, Some(3000))]);
        assert_eq!(
            at(14_500),
            [("Ignite", Some(6), true, Some(2500)), ("Shield", Some(1), false, None)],
            "two shields of one player are one, the third is none"
        );
        assert_eq!(at(17_050), [("Ignite", Some(6), true, None)]);
        assert_eq!(
            r.on_bar(None, 3, 3000).iter().map(|o| (o.words, o.left)).collect::<Vec<_>>(),
            [("Ignite", Some(3000)), ("Ghost", None)],
            "one Ghost alone may have been cut short"
        );
        assert!(r.on_bar(Some(Team::Red), 0, 14_500).is_empty(), "red does not see them");
    }
}
