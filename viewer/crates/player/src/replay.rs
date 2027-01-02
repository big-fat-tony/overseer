//! The game in memory, filled as the file arrives, and questions about a moment.
use crate::body::{swings, Swing};
use crate::now::*;
use ovr_format::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub(crate) type Rows = Vec<(Ms, i32)>;
/// The value that holds at `t`; None before the first.
pub(crate) fn held(v: &[(Ms, i32)], t: Ms) -> Option<i32> {
    v.partition_point(|r| r.0 <= t).checked_sub(1).map(|i| v[i].1)
}
fn during(v: &[(Ms, Ms)], t: Ms) -> bool {
    v.iter().any(|s| s.0 <= t && t < s.1)
}

/// Steps of PLACE_MS in a segment.
pub(crate) const STEPS: usize = (SEGMENT_MS / PLACE_MS) as usize;
/// A segment with its rows unpacked; in `s` itself these are empty then, see [`unpacked`].
#[derive(Clone)]
pub(crate) struct Part {
    pub s: Segment,
    pub champions: Vec<ChampionRows>,
    pub(crate) units: Vec<[Rows; 2]>,
    pub bodies: Vec<UnitRows>,
    /// Where a unit is in `units`.
    pub unit: HashMap<Who, usize>,
}
#[derive(Clone)]
pub(crate) struct UnitRows {
    pub strikes: Vec<(Ms, Who)>,
    pub swings: Vec<Swing>,
    /// Units walked until the start of each leg.
    pub walked: Vec<f64>,
}
#[derive(Clone)]
pub(crate) struct ChampionRows {
    pub places: Vec<Point>,
    /// Units walked until each place.
    pub walked: Vec<f64>,
    pub look: Rows,
    pub attack_speed: Rows,
    pub(crate) hp: Rows,
    hp_max: Rows,
    mana: Rows,
    mana_max: Rows,
    shield: Rows,
}
pub(crate) struct TableRows {
    pub t: Tables,
    pub strikes: Vec<Vec<(Ms, Who)>>,
    pub swings: Vec<Vec<Swing>>,
    level: Vec<Rows>,
    gold: Vec<Rows>,
    hp: Vec<Rows>,
}

impl ChampionRows {
    fn of(c: &Champion) -> ChampionRows {
        let places = c.places.rows();
        let mut sum = c.walked as f64;
        let walked = (0..places.len()).map(|i| {
            if i > 0 && !c.jumps.contains(&(i as u16)) {
                sum += far(places[i - 1], places[i]);
            }
            sum
        });
        ChampionRows {
            walked: walked.collect(),
            look: c.look.rows(),
            attack_speed: c.attack_speed.rows(),
            hp: c.hp.rows(),
            hp_max: c.hp_max.rows(),
            mana: c.mana.rows(),
            mana_max: c.mana_max.rows(),
            shield: c.shield.rows(),
            places,
        }
    }
}
impl UnitRows {
    fn of(u: &Unit) -> UnitRows {
        let mut sum = u.walked as f64;
        let walked = u.legs.iter().enumerate().map(|(i, l)| {
            let before = sum;
            if let Some(n) = u.legs.get(i + 1).filter(|_| !l.dash) {
                sum += on_foot(l, n.t as f64);
            }
            before
        });
        let strikes = u.strikes.rows();
        UnitRows { walked: walked.collect(), swings: swings(&u.starts.rows(), &u.slots, &u.windups, &strikes), strikes }
    }
}
/// What the rows were made of is not kept beside them.
/// The places say up to so much later than the game that somebody blinked (ms).
const LATE: Ms = 200;
/// Who comes into sight just before the places jump has landed already: the others see them only from then on, or they would stand for a moment where
/// they came from, and nobody saw them there. (What goes on from the part before begins with this one, and stays.)
fn landed(t0: Ms, c: &mut Champion) {
    let jumps = &c.jumps;
    for s in c.seen.iter_mut().filter(|s| s.0 > t0) {
        let jump = jumps.iter().map(|j| t0 + Ms::from(*j) * PLACE_MS).find(|j| s.0 < *j && *j <= s.0 + LATE);
        s.0 = jump.unwrap_or(s.0);
    }
    c.seen.retain(|s| s.0 < s.1);
}
fn unpacked(s: &mut Segment) {
    for c in &mut s.champions {
        c.places = Places::default();
        [&mut c.look, &mut c.attack_speed, &mut c.hp, &mut c.hp_max, &mut c.mana, &mut c.mana_max, &mut c.shield].into_iter().for_each(|x| *x = Steps::default());
    }
    for u in &mut s.units {
        (u.hp, u.hp_max, u.strikes, u.starts) = Default::default();
        (u.slots, u.windups) = Default::default();
    }
}
/// Units walked on a leg until `t`.
pub(crate) fn on_foot(l: &Leg, t: f64) -> f64 {
    (l.speed as f64 * (t - l.t as f64).max(0.) / 1000.).min(l.path.windows(2).map(|w| far(w[0], w[1])).sum())
}
pub(crate) fn far(a: Point, b: Point) -> f64 {
    (b[0] as f64 - a[0] as f64).hypot(b[1] as f64 - a[1] as f64)
}

fn building_now<'a>(b: &'a Building, hp: &[(Ms, i32)], t: Ms) -> BuildingNow<'a> {
    BuildingNow {
        building: b,
        standing: b.standing.iter().rev().find(|s| s.0 <= t).is_none_or(|s| s.1),
        hp: held(hp, t),
        target: b.target.partition_point(|x| x.0 <= t).checked_sub(1).and_then(|i| b.target[i].1),
    }
}
#[derive(Default)]
pub struct Replay {
    reader: Reader,
    /// Worked out when first asked for, anew after every part that arrives.
    pub(crate) waits: std::sync::OnceLock<crate::waits::All>,
    meta: Option<Meta>,
    pub(crate) tables: Option<TableRows>,
    pub(crate) coach: Coach,
    pub(crate) spoken: Spoken,
    pub(crate) ranks: Ranks,
    /// The gold in hand, per player.
    pub(crate) purses: Vec<Rows>,
    /// How many to count on, for the marksmen.
    pub(crate) assumed: Assumed,
    pub(crate) lasting: Lasting,
    pub(crate) gear: Gear,
    pub(crate) heights: Heights,
    pub(crate) fast_ways: FastWays,
    /// How large each player is, in thousandths, at each change.
    pub(crate) sizes: Vec<Rows>,
    pub(crate) stats: Option<crate::stats::Rows<8>>,
    pub(crate) more_stats: Option<crate::stats::Rows<3>>,
    /// The nexuses, and the health of each at each change.
    nexuses: Vec<(Building, Rows)>,
    /// When the inhibitors and the nexuses can be attacked.
    open: Vec<(Who, Vec<(Ms, bool)>)>,
    /// The followed player's bar and their experience.
    pub(crate) own: Option<(Own, Rows)>,
    /// For the player's own camera only (`ovr_mouse::view`).
    pub orders: Option<Orders>,
    /// With whose eyes the page looks.
    pub(crate) eyes: Option<Team>,
    pub(crate) besides: crate::realm::Besides,
    pub(crate) stops: crate::stops::Stops,
    /// No words at all.
    pub(crate) silent: Coach,
    /// Only words for this rank.
    pub(crate) rank: Option<u8>,
    /// What went right and wrong in the player's games before this one, oldest first.
    pub(crate) before: Vec<crate::goal::Tally>,
    /// Which notes on skill shots do not hold.
    pub(crate) late: crate::notes::Late,
    /// The user's, whether or not only its words are asked for.
    pub(crate) own_rank: Option<u8>,
    /// They were asked for, but the rank is not known.
    pub(crate) rank_unknown: bool,
    pub(crate) shown: Option<Shown>,
    helpers: Option<Helpers>,
    fights: Option<Fights>,
    /// What they are made of.
    pub(crate) breakdown: Option<Breakdown>,
    pub(crate) asks: bool,
    /// It is paused: nothing flickers, so the card says what holds at this very moment.
    pub(crate) still: bool,
    pub(crate) changed: crate::whatif::Changed,
    pub(crate) rest: crate::fight::Others,
    followed: crate::followed::All,
    told: Option<Told>,
    pub(crate) ranges: Option<crate::ranges::Rows>,
    pub(crate) soldiers: Option<Soldiers>,
    bounces: Option<Bounces>,
    pub(crate) aims: Aims,
    pub(crate) parts: BTreeMap<u32, Arc<Part>>,
    pub(crate) paces: crate::pace::Paces,
    /// The big monster of every camp that a champion killed: when it came, when it died, by whom, and where it stood.
    pub(crate) big: HashMap<Who, (Ms, Ms, u8, Point)>,
}
impl Replay {
    /// More bytes of the file. After an error the file is of no use.
    pub fn push(&mut self, b: &[u8]) -> Result<(), Error> {
        self.reader.push(b);
        while let Some(s) = self.reader.next()? {
            self.take(s);
        }
        Ok(())
    }
    /// The next section of the file.
    pub fn take(&mut self, s: Section) {
        match s {
            Section::Meta(m) => self.meta = Some(m),
            Section::Tables(t) => {
                self.waits.take();
                self.tables = Some(TableRows {
                    level: t.players.iter().map(|p| p.level.rows()).collect(),
                    gold: t.players.iter().map(|p| p.gold.rows()).collect(),
                    hp: t.buildings.iter().map(|b| b.hp.rows()).collect(),
                    strikes: t.buildings.iter().map(|b| b.strikes.rows()).collect(),
                    swings: t.buildings.iter().map(|b| swings(&b.starts.rows(), &[], &b.windups, &b.strikes.rows())).collect(),
                    t,
                })
            }
            Section::Coach(c) => self.coach = crate::notes::set_right(c),
            Section::Shown(s) => self.shown = Some(s),
            Section::Helpers(h) => self.helpers = Some(h),
            Section::Fights(f) => self.fights = Some(f),
            Section::Breakdown(b) => self.breakdown = Some(b),
            // (nothing for this program: only that a fight can be asked for again)
            Section::Inputs(_) => self.asks = true,
            Section::Followed(f) => self.followed.put(f),
            Section::Rest(x) => self.rest = x.into(),
            Section::Spoken(mut x) => {
                x.of.iter_mut().for_each(|n| n.coach = crate::notes::set_right(std::mem::take(&mut n.coach)));
                self.spoken = x;
            }
            Section::Ranks(x) => self.ranks = x,
            Section::Purses(x) => self.purses = x.of.iter().map(Steps::rows).collect(),
            Section::Assumed(x) => self.assumed = x,
            Section::Lasting(x) => {
                self.as_recorded();
                self.lasting = x;
            }
            Section::Gear(mut x) => {
                self.sizes = std::mem::take(&mut x.size).iter().map(Steps::rows).collect();
                self.gear = x;
            }
            Section::Heights(x) => {
                self.as_recorded();
                self.heights = x;
            }
            Section::FastWays(x) => {
                self.as_recorded();
                self.fast_ways = x;
            }
            Section::Stats(x) => self.stats = Some((&x).into()),
            Section::MoreStats(x) => self.more_stats = Some((&x).into()),
            Section::Structures(x) => {
                self.nexuses = x.nexuses.into_iter().map(|b| (b.hp.rows(), b)).map(|(h, b)| (b, h)).collect();
                self.open = x.open;
            }
            Section::Own(x) => {
                let xp = x.xp.rows();
                self.own = Some((x, xp));
            }
            Section::Orders(x) => self.orders = Some(x),
            Section::Told(x) => self.told = Some(x),
            Section::Ranges(r) => self.ranges = Some(r.into()),
            Section::Aims(a) => self.aims = a,
            Section::Soldiers(s) => self.soldiers = Some(s),
            Section::Bounces(b) => self.bounces = Some(b),
            Section::Segment(mut s) => {
                s.champions.iter_mut().for_each(|c| landed(s.t0, c));
                let champions = s.champions.iter().map(ChampionRows::of).collect();
                let units = s.units.iter().map(|u| [u.hp.rows(), u.hp_max.rows()]).collect();
                let bodies = s.units.iter().map(UnitRows::of).collect();
                let unit = s.units.iter().enumerate().map(|(i, u)| (u.id, i)).collect();
                unpacked(&mut s);
                self.put(s.t0 / SEGMENT_MS, Arc::new(Part { s, champions, units, bodies, unit }));
            }
        }
    }
    /// The segment of that time as `of` has it, without a second copy: for two games that are the same there.
    pub fn share(&mut self, of: &Replay, t: Ms) {
        if let Some(p) = of.parts.get(&(t / SEGMENT_MS)) {
            self.put(t / SEGMENT_MS, p.clone());
        }
    }
    fn put(&mut self, k: u32, p: Arc<Part>) {
        self.waits.take();
        self.as_recorded();
        for u in p.s.units.iter().filter(|u| u.kind == UnitKind::Monster) {
            if let (Some(gone), Some(by), Some(at)) = (u.gone, u.killer.filter(|k| *k < PLAYERS as Who), u.legs.first().and_then(|l| l.path.first())) {
                self.big.entry(u.id).or_insert((u.born, gone, by as u8, *at));
            }
        }
        if !self.parts.contains_key(&k) {
            self.paces.add(&p.s);
        }
        self.parts.insert(k, p);
    }
    /// Call when the last byte is in: a file that stops in the middle of a section was cut off.
    pub fn finish(&self) -> Result<(), Error> {
        if self.reader.rest() > 0 || self.meta.is_none() || self.tables.is_none() || self.loaded() < self.end() {
            return Err(Error::Broken("it stops before the end of the game; the rest of the file is missing".into()));
        }
        Ok(())
    }
    pub fn meta(&self) -> Option<&Meta> {
        self.meta.as_ref()
    }
    /// Whether the decoder could not read this table, or a part of it that matters: which items somebody has is known without how many of each.
    pub fn lacks(&self, table: &str) -> bool {
        let is = |what: &str| match what.split_once(':') {
            Some((name, parts)) => name == table && parts.trim() != "count",
            None => what == table,
        };
        self.meta.as_ref().is_some_and(|m| m.missing.iter().any(|x| is(&x.what)))
    }
    /// Whether it could not read this one part of a table.
    pub fn lacks_part(&self, table: &str, part: &str) -> bool {
        let is = |what: &str| what.split_once(':').is_some_and(|(name, parts)| name == table && parts.split(',').any(|p| p.trim() == part));
        self.meta.as_ref().is_some_and(|m| m.missing.iter().any(|x| is(&x.what)))
    }
    /// What stands on a spell: "12", or "0.4" with `tenths`; "~12" or "~3m" where only the casts say it, "?" where they say nothing either.
    pub fn cooldown(&self, left: Ms, tenths: bool) -> String {
        self.cooldown_words(left, tenths, true)
    }
    /// The same, where this one number may be `sure` or not.
    pub fn cooldown_words(&self, left: Ms, tenths: bool, sure: bool) -> String {
        let unsure = !sure || self.lacks("cooldowns");
        match left {
            0 => if self.lacks("cooldowns") { "?" } else { "" }.into(),
            1..1000 if tenths && !unsure => format!("{:.1}", left as f64 / 1000.),
            // (three figures and the sign are wider than the picture)
            99_001.. if unsure => format!("~{}m", (left + 30_000) / 60_000),
            _ => format!("{}{}", if unsure { "~" } else { "" }, left.div_ceil(1000)),
        }
    }
    pub fn tables(&self) -> Option<&Tables> {
        self.tables.as_ref().map(|t| &t.t)
    }
    /// What was worked out beforehand for the helpers; None: nothing, or it has not arrived.
    pub fn helpers(&self) -> Option<&Helpers> {
        self.helpers.as_ref()
    }
    /// Who wins the fights, for the file's own player; None: the file has none, or they have not arrived.
    pub fn fights(&self) -> Option<&Fights> {
        self.fights.as_ref()
    }
    /// The same, if there is any about this player. Of others than the file's own (`Helpers::me`) only last hits and skill shots.
    pub fn made(&self, player: u8) -> Option<&Helpers> {
        self.helpers().filter(|h| h.me == Some(player)).or_else(|| self.followed.of(player))
    }
    /// What can be told of any player; None: the file has none, or it has not arrived.
    pub fn said(&self) -> Option<&Told> {
        self.told.as_ref()
    }
    /// None: no Miss Fortune in this game, or it has not arrived.
    pub fn bounces(&self) -> Option<&Bounces> {
        self.bounces.as_ref()
    }
    pub fn end(&self) -> Ms {
        self.meta.as_ref().map_or(0, |m| m.end)
    }
    /// Up to here everything has arrived without a gap.
    pub fn loaded(&self) -> Ms {
        let n = self.parts.keys().enumerate().take_while(|(i, k)| *i as u32 == **k).count() as Ms;
        (n * SEGMENT_MS).min(self.end())
    }
    /// The segment of that time; the very end belongs to the last one.
    pub(crate) fn part(&self, t: Ms) -> Option<&Part> {
        let last = self.end().saturating_sub(1) / SEGMENT_MS;
        self.parts.get(&(t / SEGMENT_MS).min(last)).map(|p| &**p)
    }

    /// Whether the file says what a camera should show; it may still be on its way.
    pub fn has_aims(&self) -> bool {
        !self.aims.of.is_empty()
    }
    /// Where a champion was at step `i` of PLACE_MS from the start of the game. None: not loaded, or not known.
    pub(crate) fn step(&self, h: u8, i: usize) -> Option<Point> {
        self.places(h, i / STEPS).get(i % STEPS).copied()
    }
    /// All of them of one segment.
    pub(crate) fn places(&self, h: u8, segment: usize) -> &[Point] {
        self.parts.get(&(segment as u32)).and_then(|p| p.champions.get(h as usize)).map_or(&[], |c| &c.places)
    }
    pub(crate) fn champion_part(&self, h: u8, t: Ms) -> Option<&Champion> {
        self.part(t)?.s.champions.get(h as usize)
    }
    /// When the other team last saw a champion; None: never, or in a part that is not loaded.
    pub fn last_sight(&self, h: u8, t: Ms) -> Option<Ms> {
        let parts = self.parts.range(..=t / SEGMENT_MS).rev();
        parts.filter_map(|(_, p)| p.s.champions.get(h as usize)?.seen.iter().filter(|s| s.0 <= t).map(|s| s.1.min(t)).max()).next()
    }
    /// The ten champions; empty where the game is not loaded. One whose place is not known is left out. `t` in milliseconds, with fractions.
    pub fn champions(&self, t: f64) -> Vec<ChampionNow<'_>> {
        let ms = t.max(0.) as Ms;
        let Some(p) = self.part(ms) else { return vec![] };
        (0..p.champions.len())
            .filter_map(|h| {
                let (c, r) = (&p.s.champions[h], &p.champions[h]);
                let (mut at, mut unsure) = place(c, &r.places, t - p.s.t0 as f64)?;
                let death = self.tables.as_ref().and_then(|x| x.t.players.get(h)?.dead.iter().rev().find(|d| d.0 <= ms)).filter(|d| d.1.is_none_or(|b| b > ms));
                // a body stays where it fell; the replay's walking orders may go on
                let body = death.and_then(|_| self.champion_body(h as u8, t));
                if let Some(fell) = body.and_then(|b| b.fell(ms)) {
                    let there = || {
                        let q = self.part(fell).filter(|_| fell < ms)?;
                        place(q.s.champions.get(h)?, &q.champions.get(h)?.places, (fell - q.s.t0) as f64)
                    };
                    (at, unsure) = there().unwrap_or((at, unsure));
                }
                Some(ChampionNow {
                    player: h as u8,
                    at,
                    unsure,
                    hp: held(&r.hp, ms),
                    hp_max: held(&r.hp_max, ms),
                    mana: held(&r.mana, ms),
                    mana_max: held(&r.mana_max, ms),
                    shield: held(&r.shield, ms),
                    level: self.level(h, ms),
                    dead: death.is_some(),
                    risen: death.is_some() && body.is_some_and(|b| b.risen(ms)),
                    back: death.and_then(|d| d.1),
                    seen_by_enemy: during(&c.seen, ms),
                    control: c.control.iter().filter(|x| x.0 <= ms && ms < x.1).map(|x| x.2.as_str()).collect(),
                    recall: c.recall.iter().find(|x| x.0 <= ms && ms < x.1).map(|x| (self.recalled(h as u8, x, t), x.3)),
                })
            })
            .collect()
    }
    pub(crate) fn level(&self, h: usize, t: Ms) -> Option<i32> {
        held(self.tables.as_ref()?.level.get(h)?, t)
    }
    pub fn units(&self, t: f64) -> impl Iterator<Item = UnitNow<'_>> {
        let ms = t.max(0.) as Ms;
        self.part(ms).into_iter().flat_map(move |p| {
            p.s.units.iter().zip(&p.units).filter(move |(u, _)| u.born <= ms && u.gone.is_none_or(|g| ms < g)).map(move |(u, r)| UnitNow {
                unit: u,
                at: on_legs(&u.legs, t),
                hp: held(&r[0], ms),
                hp_max: held(&r[1], ms),
                seen: [u.team == Team::Blue || during(&u.seen[0], ms), u.team == Team::Red || during(&u.seen[1], ms)],
            })
        })
    }
    pub fn shots(&self, t: f64) -> impl Iterator<Item = ShotNow<'_>> {
        let ms = t.max(0.) as Ms;
        self.part(ms).into_iter().flat_map(move |p| self.projectiles(p).iter().filter_map(move |s| Some(ShotNow { shot: s, at: fly(s, t)? })))
    }
    /// The shots that fly at `t` or did within the last `back` milliseconds, each once.
    pub fn recent_shots(&self, t: f64, back: Ms) -> Vec<&Projectile> {
        let ms = t.max(0.) as Ms;
        let old = ms.saturating_sub(back);
        let mut v: Vec<&Projectile> = vec![];
        for p in [old, ms].into_iter().take(if old / SEGMENT_MS == ms / SEGMENT_MS { 1 } else { 2 }).filter_map(|t| self.part(t)) {
            // (one over the border of two segments is in both; two that fly to the same place at once come from two)
            for s in self.projectiles(p).iter().filter(|s| s.t <= ms && s.end.is_none_or(|e| e > old) && (s.end.is_some() || fly(s, old.max(s.t) as f64).is_some())) {
                if !v.iter().any(|x| x.t == s.t && x.by == s.by && x.from == s.from && x.to == s.to && x.spell == s.spell) {
                    v.push(s);
                }
            }
        }
        v
    }
    /// What was shot from `since` to `t`, also what is gone by now.
    pub fn shots_since(&self, since: f64, t: f64) -> impl Iterator<Item = &Projectile> {
        self.part(t.max(0.) as Ms).into_iter().flat_map(move |p| self.projectiles(p).iter().filter(move |s| s.t as f64 >= since && s.t as f64 <= t))
    }
    /// The names of all that flies or is cast, by the segments that are here.
    pub fn spells(&self) -> impl Iterator<Item = (u32, impl Iterator<Item = &str>)> {
        self.parts.iter().map(|(i, p)| (*i, p.s.projectiles.iter().map(|x| x.spell.as_str()).chain(p.s.casts.iter().map(|c| c.spell.as_str()))))
    }
    /// Casts of the last `back` milliseconds (at most 3 s), without the parts of spells.
    pub fn casts(&self, t: f64, back: Ms) -> impl Iterator<Item = &Cast> {
        self.all_casts(t, back).filter(|c| c.slot < SLOT_PART)
    }
    /// The last cast until `t` of which `is` is true, however long ago.
    pub fn last_cast(&self, t: f64, is: impl Fn(&Cast) -> bool) -> Option<&Cast> {
        let ms = t.max(0.) as Ms;
        self.parts.range(..=ms / SEGMENT_MS).rev().find_map(|(_, p)| p.s.casts.iter().filter(|c| c.t <= ms && is(c)).max_by_key(|c| c.t))
    }
    /// The same for the parts of spells, which champions cast by themselves.
    pub fn cast_parts(&self, t: f64, back: Ms) -> impl Iterator<Item = &Cast> {
        self.all_casts(t, back).filter(|c| c.slot >= SLOT_PART)
    }
    fn all_casts(&self, t: f64, back: Ms) -> impl Iterator<Item = &Cast> {
        let ms = t.max(0.) as Ms;
        self.part(ms).into_iter().flat_map(move |p| p.s.casts.iter().filter(move |c| c.t <= ms && ms < c.t + back))
    }
    /// The damage a champion did other than with attacks from `since` to `t`, at most FLOWN_MS of it.
    pub fn dealt(&self, by: u8, since: f64, t: f64) -> impl Iterator<Item = &Dealt> {
        let v = self.part(t.max(0.) as Ms).and_then(|p| p.s.champions.get(by as usize)).map_or(&[][..], |c| &c.dealt);
        v[v.partition_point(|x| (x.t as f64) < since)..].iter().take_while(move |x| x.t as f64 <= t)
    }
    pub fn pings(&self, t: f64, back: Ms) -> impl Iterator<Item = &Ping> {
        let ms = t.max(0.) as Ms;
        self.part(ms).into_iter().flat_map(move |p| p.s.pings.iter().filter(move |c| c.t <= ms && ms < c.t + back))
    }
    pub fn buildings(&self, t: Ms) -> impl Iterator<Item = BuildingNow<'_>> {
        self.tables.iter().flat_map(move |x| {
            x.t.buildings.iter().zip(&x.hp).map(move |(b, hp)| building_now(b, hp, t))
        })
    }
    /// All of [`Replay::buildings`], and after them the nexuses, if the game tells their health.
    pub fn structures(&self, t: Ms) -> impl Iterator<Item = BuildingNow<'_>> {
        self.buildings(t).chain(self.nexuses.iter().map(move |(b, hp)| building_now(b, hp, t)))
    }
    /// A building by its number, a nexus too: the one that blows and shots call it by. (Games made before data number 7 have other numbers for the inhibitors and
    /// the nexuses, which no blow has.)
    pub fn building(&self, who: Who) -> Option<&Building> {
        self.all_buildings().find(|b| b.id == who)
    }
    /// Every building the file knows, the nexuses last, if it knows them.
    pub fn all_buildings(&self) -> impl Iterator<Item = &Building> {
        self.tables.iter().flat_map(|x| &x.t.buildings).chain(self.nexuses.iter().map(|n| &n.0))
    }
    /// Whether this inhibitor or nexus can be attacked, which everybody knows: what stands before it has fallen. Not known: no.
    pub fn is_open(&self, who: Who, t: Ms) -> bool {
        let of = self.open.iter().find(|o| o.0 == who).map_or(&[][..], |o| &o.1);
        of.partition_point(|o| o.0 <= t).checked_sub(1).is_some_and(|i| of[i].1)
    }
    /// The health of a building, the n-th of [`Replay::structures`], at each change.
    pub fn changes(&self, n: usize) -> &[(Ms, i32)] {
        let Some(x) = &self.tables else { return &[] };
        x.hp.get(n).or_else(|| Some(&self.nexuses.get(n.checked_sub(x.hp.len())?)?.1)).map_or(&[], |v| v)
    }
    /// When the health of a building, the n-th of [`Replay::buildings`], first was `at_most` that.
    pub fn first_down_to(&self, n: usize, at_most: f32) -> Option<Ms> {
        self.changes(n).iter().find(|h| h.1 as f32 <= at_most).map(|h| h.0)
    }
    pub fn score(&self, h: u8, t: Ms) -> Score {
        let Some(x) = &self.tables else { return Score::default() };
        let Some(p) = x.t.players.get(h as usize) else { return Score::default() };
        let mut s = Score {
            assists: (!self.lacks_part("deaths", "assists")).then_some(0),
            gold: held(&x.gold[h as usize], t),
            purse: self.purses.get(h as usize).and_then(|p| held(p, t)),
            level: self.level(h as usize, t),
            ..Default::default()
        };
        for e in x.t.events.iter().take_while(|e| e.t <= t) {
            if let What::Kill { victim, killer, assists } = &e.what {
                s.kills += (*killer == Some(h)) as u32;
                s.deaths += (*victim == h) as u32;
                s.assists = s.assists.map(|n| n + assists.contains(&h) as u32);
            }
        }
        s.cs = p.minions.partition_point(|m| *m <= t) as u32 + crate::camps(&p.monsters, t);
        for (_, slot, item, _) in p.items.iter().take_while(|i| i.0 <= t) {
            if let Some(i) = s.items.get_mut(*slot as usize) {
                *i = *item;
            }
        }
        s.ready_at = std::array::from_fn(|slot| self.ready(h, slot as u8, t));
        s
    }
    pub fn item_name(&self, id: u32) -> Option<&str> {
        self.tables.as_ref()?.t.items.iter().find(|i| i.0 == id).map(|i| i.1.as_str())
    }
    /// None: a file made before these numbers were in it.
    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }
    /// The payments of a player in the last `back` milliseconds.
    pub fn gold(&self, h: u8, t: f64, back: Ms) -> &[Gold] {
        self.shown.as_ref().and_then(|s| s.gold.get(h as usize)).map_or(&[], |v| last(v, t, back, |g| g.t))
    }
    /// The damage of champions and to champions in the last `back` milliseconds.
    pub fn hits(&self, t: f64, back: Ms) -> &[Hit] {
        self.shown.as_ref().map_or(&[], |s| last(&s.hits, t, back, |h| h.t))
    }
    /// The rank of Q W E R (0-3); 0: not learned yet, None: not known.
    pub fn rank(&self, h: u8, slot: u8, t: Ms) -> Option<u8> {
        let v = self.shown.as_ref()?.ranks.get(h as usize)?;
        Some(v.iter().take_while(|r| r.0 <= t).filter(|r| r.1 == slot).last().map_or(0, |r| r.2))
    }
    /// Since when a champion has its level, and which.
    pub fn level_since(&self, h: u8, t: Ms) -> Option<(Ms, i32)> {
        let v = self.tables.as_ref()?.level.get(h as usize)?;
        v.partition_point(|r| r.0 <= t).checked_sub(1).map(|i| v[i])
    }
    /// How much health somebody had at `t`.
    pub fn health(&self, who: Who, t: f64) -> Option<i32> {
        let ms = t.max(0.) as Ms;
        let p = self.part(ms)?;
        held(if (who as usize) < PLAYERS { &p.champions.get(who as usize)?.hp } else { &p.units[*p.unit.get(&who)?][0] }, ms)
    }
    /// Every change of a building's health; None: it is no building.
    pub(crate) fn building_healths(&self, who: Who) -> Option<&[(Ms, i32)]> {
        let x = self.tables.as_ref()?;
        let n = x.t.buildings.iter().chain(self.nexuses.iter().map(|n| &n.0)).position(|b| b.id == who)?;
        Some(self.changes(n))
    }
    /// Where somebody is, or where it died. None: not in this part of the game, or not known.
    pub fn whereabouts(&self, who: Who, t: f64) -> Option<[f64; 2]> {
        if (who as usize) < PLAYERS {
            return self.champions(t).iter().find(|c| c.player as Who == who).map(|c| c.at);
        }
        let of = |t: f64| {
            let p = self.part(t.max(0.) as Ms)?;
            let u = &p.s.units[*p.unit.get(&who)?];
            Some(on_legs(&u.legs, u.gone.map_or(t, |g| t.min(g as f64))))
        };
        // (what died just before a segment began may be in the one before only)
        of(t).or_else(|| of(t - 1000.)).or_else(|| self.building(who).map(|b| b.at.map(f64::from)))
    }
    /// Which kill in a row the one at `t` is for `h`: 2 a double kill.
    pub fn streak(&self, h: u8, t: Ms) -> Option<u8> {
        self.shown.as_ref()?.streaks.iter().find(|s| s.1 == h && s.0.abs_diff(t) <= SAME_MS).map(|s| s.2)
    }
    /// The bounty that was on a champion that died at `t`.
    pub fn bounty(&self, victim: u8, t: Ms) -> Option<u16> {
        self.shown.as_ref()?.bounties.iter().find(|b| b.1 == victim && b.0.abs_diff(t) <= SAME_MS).map(|b| b.2)
    }
    /// Camps that are gone, and when each comes back.
    pub fn gone(&self, t: Ms) -> impl Iterator<Item = (&Camp, Ms)> {
        self.shown()
            .into_iter()
            .flat_map(|s| &s.camps)
            .filter(move |c| c.cleared.is_some_and(|x| x <= t))
            .filter_map(move |c| Some((c, c.next.filter(|n| *n > t)?)))
    }
    /// What `h` carries from monsters, and how long it still lasts.
    pub fn boons(&self, h: u8, t: Ms) -> impl Iterator<Item = (Boon, Ms)> + '_ {
        self.shown().into_iter().flat_map(|s| &s.boons).filter(move |b| b.3 == h && b.0 <= t && t < b.1).map(move |b| (b.4, b.2.saturating_sub(t)))
    }
    /// Since when `h` carries this one from a monster, if they do.
    pub fn boon_since(&self, h: u8, t: Ms, which: Boon) -> Option<Ms> {
        self.shown()?.boons.iter().filter(|b| b.3 == h && b.4 == which && b.0 <= t && t < b.1).map(|b| b.0).min()
    }
}

/// Two things the replay tells of the same moment are not further apart.
const SAME_MS: Ms = 60;
/// Of rows by time those of (t - back, t].
fn last<T>(v: &[T], t: f64, back: Ms, at: impl Fn(&T) -> Ms) -> &[T] {
    let from = v.partition_point(|x| at(x) as f64 <= t - back as f64);
    &v[from..v.partition_point(|x| at(x) as f64 <= t).max(from)]
}

/// `t` from the start of the segment. Straight between two steps; a jump happens at its step.
pub(crate) fn place(c: &Champion, p: &[Point], t: f64) -> Option<([f64; 2], bool)> {
    let last = p.len().checked_sub(1)?;
    let s = (t / PLACE_MS as f64).max(0.);
    let i = (s as usize).min(last);
    let k = s - i as f64;
    let a = p[i].map(f64::from);
    let unsure = c.unsure.iter().any(|u| (u.0..u.1).contains(&(i as u16)));
    if i == last || c.jumps.contains(&(i as u16 + 1)) {
        return Some((a, unsure));
    }
    let b = p[i + 1].map(f64::from);
    Some(([a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])], unsure))
}
fn along(path: &[Point], mut d: f64) -> [f64; 2] {
    for w in path.windows(2) {
        let (a, b) = (w[0].map(f64::from), w[1].map(f64::from));
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if d < l {
            let k = d / l;
            return [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])];
        }
        d -= l;
    }
    path.last().map_or([0., 0.], |p| p.map(f64::from))
}
pub(crate) fn on_legs(l: &[Leg], t: f64) -> [f64; 2] {
    let i = l.partition_point(|l| l.t as f64 <= t).saturating_sub(1);
    let Some(l) = l.get(i) else { return [0., 0.] };
    along(&l.path, l.speed as f64 * (t - l.t as f64).max(0.) / 1000.)
}
/// None before it starts and after it is over.
pub(crate) fn fly(s: &Projectile, t: f64) -> Option<[f64; 2]> {
    let dt = t - s.t as f64;
    if dt < 0. || s.end.is_some_and(|e| t >= e as f64) || s.speed == 0 {
        return None;
    }
    let (a, b) = (s.from.map(f64::from), s.to.map(f64::from));
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let d = s.speed as f64 * dt / 1000.;
    if d >= l {
        // without an end it is over when it is there
        return s.end.map(|_| b);
    }
    Some([a[0] + d / l * (b[0] - a[0]), a[1] + d / l * (b[1] - a[1])])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_blinks_into_sight_is_seen_from_when_they_are_there() {
        let seen = |spans: &[(Ms, Ms)]| {
            let mut c = Champion { jumps: vec![10], seen: spans.to_vec(), ..Default::default() };
            landed(30_000, &mut c);
            c.seen
        };
        assert_eq!(seen(&[(30_930, 35_000)]), [(31_000, 35_000)], "not where they came from");
        assert_eq!(seen(&[(30_930, 30_980)]), [], "gone again before that");
        for same in [(30_000, 35_000), (30_700, 35_000), (31_000, 35_000), (31_050, 35_000)] {
            assert_eq!(seen(&[same]), [same]);
        }
    }

    #[test]
    fn cooldown_says_how_sure_it_is() {
        let of = |what: Option<&str>| Replay {
            meta: Some(Meta { missing: what.into_iter().map(|w| Missing { what: w.into(), why: String::new() }).collect(), ..Default::default() }),
            ..Default::default()
        };
        let all = |r: Replay| [(0, true), (400, true), (400, false), (11_200, true)].map(|(left, tenths)| r.cooldown(left, tenths));
        assert_eq!(all(of(None)), ["", "0.4", "1", "12"]);
        assert_eq!(all(of(Some("cooldowns: left"))), ["?", "~1", "~1", "~12"]);
        assert_eq!([99_000, 99_001, 183_000].map(|left| of(Some("cooldowns: left")).cooldown(left, true)), ["~99", "~2m", "~3m"]);
        assert_eq!(all(of(Some("cooldowns: count"))), ["", "0.4", "1", "12"]);
    }

    #[test]
    fn two_shots_that_come_together_at_one_place_are_two() {
        let shot = |from| Projectile { by: 1, slot: 0, t: 29_900, from, to: [500, 500], speed: 700, end: Some(30_900), spell: "soul".into() };
        let part = |t0| Segment { t0, projectiles: vec![shot([0, 0]), shot([900, 0])], ..Default::default() };
        let mut r = Replay::default();
        let meta = Meta { end: 2 * SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        r.push(&write(&meta, &Tables::default(), None, None, &[part(0), part(SEGMENT_MS)])).unwrap();
        assert_eq!([29_950., 30_500.].map(|t| r.recent_shots(t, 1000).len()), [2; 2], "each once, also over the border");
    }

    fn unit(id: Who, born: Ms, gone: Option<Ms>, legs: Vec<Leg>) -> Unit {
        Unit {
            id,
            kind: UnitKind::Melee,
            team: Team::Blue,
            name: None,
            owner: None,
            born,
            gone,
            killer: None,
            legs,
            hp: Steps::new([(born, 465)]),
            hp_max: Steps::new([(born, 465)]),
            strikes: Marks::default(),
            starts: Marks::default(),
            slots: vec![],
            windups: vec![],
            walked: 0,
            seen: [vec![], vec![(100, 200)]],
        }
    }
    /// Two segments; champion 0 walks 10 units a step to the right and blinks by 400 at step 5.
    fn game() -> (Vec<u8>, usize) {
        let n = (SEGMENT_MS / PLACE_MS) as i16;
        let x = |i: i16| 10 * i + if i >= 5 { 400 } else { 0 };
        let seg = |k: i16| {
            let places: Vec<Point> = (0..=n).map(|i| [x(k * n + i), 50]).collect();
            let c = Champion {
                places: Places::new(&places),
                jumps: if k == 0 { vec![5] } else { vec![] },
                unsure: if k == 0 { vec![(5, 15)] } else { vec![] },
                hp: if k == 0 { Steps::new([(1000, 500), (29_000, 300)]) } else { Steps::new([(30_000, 300), (31_000, 0)]) },
                seen: vec![(k as Ms * SEGMENT_MS, k as Ms * SEGMENT_MS + 500)],
                recall: vec![(1000, 9000, false, false)],
                ..Default::default()
            };
            let leg = |t, speed, path: &[Point]| Leg { t, speed, path: path.to_vec(), dash: false };
            let units = if k == 0 {
                vec![unit(1007, 100, Some(5000), vec![leg(1000, 100, &[[0, 0], [100, 0], [100, 100]]), leg(4000, 100, &[[9, 9]])])]
            } else {
                vec![]
            };
            let shot = |t, speed, end| Projectile { by: 0, slot: 0, t, from: [0, 0], to: [1000, 0], speed, end, spell: String::new() };
            Segment {
                t0: k as Ms * SEGMENT_MS,
                champions: vec![c, Champion::default()],
                units,
                projectiles: vec![shot(1000, 1000, Some(1500)), shot(3000, 1000, None), shot(9000, 0, None)],
                ..Default::default()
            }
        };
        let players = vec![
            PlayerTable {
                level: Steps::new([(0, 1), (5000, 2)]),
                dead: vec![(31_000, Some(41_000)), (50_000, None)],
                minions: vec![10, 20],
                monsters: vec![(5, 200), (6, 100), (7, 100)],
                items: vec![(1, 0, Some(1055), 1), (9, 0, None, 0), (9, 6, Some(3340), 1)],
                cooldowns: vec![(100, 0, 8100)],
                ..Default::default()
            },
            PlayerTable::default(),
        ];
        let events = vec![Event { t: 31_000, at: None, what: What::Kill { victim: 0, killer: Some(1), assists: vec![1] } }];
        let buildings = vec![Building {
            id: 9,
            team: Team::Red,
            kind: BuildingKind::Nexus,
            lane: Lane::Base,
            at: [0, 0],
            hp: Steps::new([(0, 5000)]),
            hp_max: Some(5000),
            standing: vec![(100, false), (300, true)],
            target: vec![(50, Some(3)), (60, None)],
            strikes: Marks::default(),
            starts: Marks::default(),
            windups: vec![],
        }];
        let coach =
            Coach { plan: vec![Advice { t: 10, t1: 20, now: "go".into(), why: String::new(), next: None, mark: Mark::None, did: None }], ..Default::default() };
        let meta = Meta { end: 55_000, ..Default::default() };
        let gold = |t, on, tenths| Gold { t, on, tenths };
        let shown = Shown {
            gold: vec![vec![gold(1000, 1007, 140), gold(5000, 1007, 200), gold(5000, 0, 50)]],
            ranks: vec![vec![(10, 0, 1), (20, 2, 1), (30, 0, 2)]],
            streaks: vec![(31_010, 1, 2)],
            bounties: vec![(31_000, 0, 150)],
            ..Default::default()
        };
        let head = write(
            &meta,
            &Tables { players: players.clone(), buildings: buildings.clone(), events: events.clone(), items: vec![] },
            Some(&coach),
            Some(&shown),
            &[seg(0)],
        )
        .len();
        (write(&meta, &Tables { players, buildings, events, items: vec![] }, Some(&coach), Some(&shown), &[seg(0), seg(1)]), head)
    }
    fn open() -> Replay {
        let mut r = Replay::default();
        r.push(&game().0).unwrap();
        r.finish().unwrap();
        r
    }

    #[test]
    fn places_between_steps_and_at_a_jump() {
        let r = open();
        let x = |t: f64| (r.champions(t)[0].at[0], r.champions(t)[0].unsure);
        assert_eq!(x(150.), (15., false));
        assert_eq!(x(499.), (40., false), "no slide into a blink");
        assert_eq!(x(500.), (450., true));
        // over the border of two segments
        assert_eq!((x(29_950.).0, x(30_000.).0, x(30_050.).0), (3395., 3400., 3405.));
        assert_eq!(x(45_000.).0, 4900.);
        assert_eq!(r.champions(150.).len(), 1, "a champion without a place is not drawn somewhere");
    }
    #[test]
    fn any_seek_gives_the_same_as_playing() {
        let r = open();
        let forward: Vec<_> = (0..550).map(|i| format!("{:?}", r.champions(i as f64 * 100.))).collect();
        for i in (0..550).rev().step_by(7) {
            assert_eq!(format!("{:?}", r.champions(i as f64 * 100.)), forward[i]);
        }
    }
    #[test]
    fn numbers_hold_until_they_change() {
        let r = open();
        let hp = |t: f64| r.champions(t)[0].hp;
        assert_eq!([hp(999.), hp(1000.), hp(28_999.), hp(29_999.), hp(30_999.), hp(31_000.)], [None, Some(500), Some(500), Some(300), Some(300), Some(0)]);
        let c = &r.champions(5000.)[0];
        assert_eq!((c.level, c.mana, c.recall), (Some(2), None, Some((0.5, false))));
        assert!(r.champions(499.)[0].seen_by_enemy && !r.champions(500.)[0].seen_by_enemy);
    }
    #[test]
    fn deaths() {
        let r = open();
        let d = |t: f64| (r.champions(t)[0].dead, r.champions(t)[0].back);
        assert_eq!([d(30_999.), d(31_000.), d(41_000.), d(54_000.)], [(false, None), (true, Some(41_000)), (false, None), (true, None)]);
        let x = |t: f64| r.champions(t)[0].at[0];
        assert_eq!([x(31_000.), x(35_000.), x(41_000.)], [3500., 3500., 4500.], "a body stays where it fell");
    }
    #[test]
    fn units_walk_their_orders() {
        let r = open();
        let u = |t: f64| r.units(t).map(|u| u.at).next();
        assert_eq!(
            [u(99.), u(100.), u(1500.), u(2500.), u(3500.), u(4500.), u(5000.)],
            [None, Some([0., 0.]), Some([50., 0.]), Some([100., 50.]), Some([100., 100.]), Some([9., 9.]), None]
        );
        let seen = |t: f64| r.units(t).next().unwrap().seen;
        assert_eq!((seen(150.), seen(250.)), ([true, true], [true, false]));
    }
    #[test]
    fn shots_fly() {
        let r = open();
        let s = |t: f64| r.shots(t).map(|s| s.at[0]).collect::<Vec<_>>();
        assert_eq!((s(1250.), s(1500.)), (vec![250.], vec![]), "stopped on its way");
        assert_eq!((s(3999.), s(4000.), s(9500.)), (vec![999.], vec![], vec![]));
    }
    #[test]
    fn scores_and_buildings() {
        let r = open();
        let s = r.score(0, 9);
        assert_eq!((s.cs, s.items[0], s.items[6], s.deaths), (4, None, Some(3340), 0));
        assert_eq!((r.score(0, 8).items[0], r.score(0, 20).cs, r.score(0, 100).ready_at[0], r.score(0, 99).ready_at[0]), (Some(1055), 6, Some(8100), None));
        let k = r.score(1, 31_000);
        assert_eq!((k.kills, k.assists, k.gold, k.kda()), (1, Some(1), None, "1/0/1".to_string()));
        let mut old = open();
        old.meta.as_mut().unwrap().missing.push(ovr_format::Missing { what: "deaths: spell, assists".into(), why: "".into() });
        assert_eq!(old.score(1, 31_000).kda(), "1/0/?", "nobody is told to have helped in none");
        let b = |t| r.buildings(t).map(|b| (b.standing, b.target)).next().unwrap();
        assert_eq!([b(55), b(99), b(100), b(300)], [(true, Some(3)), (true, None), (false, None), (true, None)]);
        assert!(r.advice(None, 9).is_none() && r.advice(None, 10).is_some() && r.advice(None, 20).is_none());
    }
    #[test]
    fn what_the_game_shows() {
        let r = open();
        let g = |t: f64| r.gold(0, t, 1500).iter().map(|g| g.tenths).collect::<Vec<_>>();
        assert_eq!((g(999.), g(1000.), g(2499.), g(2500.), g(5000.)), (vec![], vec![140], vec![140], vec![], vec![200, 50]));
        assert_eq!([r.rank(0, 0, 9), r.rank(0, 0, 10), r.rank(0, 0, 30), r.rank(0, 3, 30), r.rank(1, 0, 30)], [Some(0), Some(1), Some(2), Some(0), None]);
        assert_eq!((r.streak(1, 31_000), r.streak(0, 31_000), r.bounty(0, 31_000)), (Some(2), None, Some(150)));
        // the dead one's place, a champion's, nobody's
        assert_eq!((r.whereabouts(1007, 5500.), r.whereabouts(0, 150.), r.whereabouts(8, 150.)), (Some([9., 9.]), Some([15., 50.]), None));
        assert_eq!((r.health(0, 1000.), r.health(1007, 200.)), (Some(500), Some(465)));
        // the bar of one its team sees; the other team doesn't
        assert_eq!((r.reaches(0, 1000., None), r.reaches(0, 1000., Some(Team::Blue)), r.reaches(1007, 5., None)), (Some(500.), Some(500.), None));
        // a file without them
        let mut old = Replay::default();
        old.push(&write(&Meta::default(), &Tables::default(), None, None, &[])).unwrap();
        assert!(old.shown().is_none() && old.gold(0, 1000., 1500).is_empty() && old.rank(0, 0, 10).is_none());
    }
    #[test]
    fn plays_while_loading() {
        let (b, first) = game();
        let mut r = Replay::default();
        r.push(&b[..first]).unwrap();
        assert_eq!((r.loaded(), r.champions(100.).len(), r.champions(30_100.).len()), (30_000, 1, 0));
        assert!(r.finish().is_err());
        r.push(&b[first..]).unwrap();
        assert_eq!((r.loaded(), r.finish()), (55_000, Ok(())));
    }
    #[test]
    fn nobody_is_held_for_longer_than_it_lasts() {
        let stun = Champion { places: Places::new(&[[5, 5]; 301]), control: vec![(1000, 2500, "stun".into()), (2000, 3000, "slow".into())], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player::default()], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default()], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, None, None, &[Segment { champions: vec![stun], ..Default::default() }])).unwrap();
        let at = |t: f64| r.champions(t)[0].control.join(", ");
        assert_eq!([999., 1000., 2499., 2500., 2999., 3000.].map(at), ["", "stun", "stun, slow", "slow", "slow", ""]);
    }
}
