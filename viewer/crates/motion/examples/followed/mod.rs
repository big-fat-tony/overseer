//! What the page shows more once somebody is followed: the spells over the bars, the tips, the numbers over the heads, the panel of the lanes, the words beside
//! the champions, and looks of the others that fade in a big fight. Asked as the page asks for it.
use super::looks;
use ovr_motion::effects::Looks;
use ovr_player::calm::{busy, Rank};
use ovr_player::format::*;
use ovr_player::plan::May;
use ovr_player::{ChampionNow, Replay};

/// So long numbers, gold and new levels rise at most (ms).
const RISE: Ms = 2200;

/// As a control: the page asks as if everybody knew everything, or as somebody of the other team would.
pub fn planted() -> bool {
    static PLANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PLANTED.get_or_init(|| std::env::var("FOLLOWED").is_ok())
}
/// One of the team, each in turn.
pub fn whom(team: Team, t: Ms) -> u8 {
    (t / PLACE_MS % 5) as u8 + if team == Team::Red { 5 } else { 0 }
}
/// `s`: the picture without the looks of the spells.
pub fn said<'a>(r: &'a Replay, me: u8, t: Ms, o: &ovr_motion::Options<'a>, s: &ovr_scene::stage::Stage) -> Vec<(&'static str, String)> {
    let (at, eyes) = (f64::from(t), o.view.filter(|_| !planted()));
    let mut all = r.champions(at);
    let bars: Vec<ChampionNow> = all.iter().filter(|c| !c.dead && r.seen_by(o.view, c, t)).cloned().collect();
    let there = |w: Who| s.actors.iter().any(|a| a.id == w);
    let lines = |v: Vec<String>| v.join("\n");
    let asks = if planted() { (me + 5) % 10 } else { me };
    let fights = r.in_fights(me, t);
    // (how many there are is only to be seen of those with a bar)
    let few = |h: u8| fights[usize::from(h)] && bars.iter().any(|c| c.player == h);
    let above = (0..PLAYERS as u8).map(|h| format!("{:?}", (h, r.above(asks, h, t, few(h))))).collect();
    let tip = |h: u8| {
        let spells: Vec<_> = (0..6).map(|k| (r.rank(h, k, r.known_at(eyes, h, t)), r.too_little(eyes, h, k, t, 60.), r.waiting(eyes, h, k, t))).collect();
        let body = bars.iter().find(|c| c.player == h).map(|c| (c.hp, c.hp_max, c.shield, c.mana, c.mana_max, c.back, c.recall));
        format!("{h} {spells:?} {:?} {:?} {:?} {:?} {body:?}", r.stats_for(eyes, h, t), r.score_for(eyes, h, t), r.own(eyes, h, t).and_then(|b| b.level), r.known_at(eyes, h, t))
    };
    let numbers = r.numbers(at, RISE, eyes, Some(me), |w| planted() || there(w)).map(|h| format!("{:?}", (h, r.whereabouts(h.to, at)))).collect();
    let levels = r.levels(&all, at, RISE, |w| planted() || there(w)).iter().map(|l| format!("{l:?}")).collect();
    let gold = |p: u8| r.gold_for(eyes, p, at, RISE).iter().map(move |g| format!("{:?}", (p, g, r.paid_at(eyes, g)))).collect::<Vec<_>>();
    let names = |p: u8| p.to_string();
    let lane = lines(r.matchup(Some(me), t).iter().map(|x| format!("{x:?}")).chain(r.lanes(Some(me), t).iter().map(|x| format!("{x:?}"))).collect());
    let card = r.fight_card(Some(me), t).ok().flatten().map(|x| format!("{x:?}"));
    let fight = lines(card.into_iter().chain(r.parts(Some(me), t, &names).map(|x| format!("{x:?}"))).collect());
    let swings = all.iter().filter(|c| c.player == me || (c.player < 5) != (me < 5)).filter_map(|c| Some(format!("{:?}", (c.at, r.swing(asks, c, t)?)))).collect();
    let feet = lines([true, false].iter().flat_map(|foes| r.feet(&all, me, t, *foes)).map(|x| format!("{x:?}")).collect());
    let words = bars.iter().filter_map(|c| {
        let p = c.player;
        let says = r.headline(p, t, &mut |x| match r.may_say(p, x) {
            May::Yes if !r.may_tell(eyes, p, x) => May::NoNew,
            may => may,
        });
        let came = r.came(eyes, p, t);
        (says.is_some() || came.is_some()).then(|| format!("{:?}", (p, says, came)))
    });
    let words = words.collect();
    if planted() {
        all.iter_mut().for_each(|c| c.seen_by_enemy = true);
    }
    let (mut stage, others) = (s.clone(), Rank::Fight.left(busy(&all, me)) as f32);
    ovr_motion::effects::effects(r, at, o, &Looks { file: &|n| looks().get(n), me: Some(me), others }, &mut stage);
    vec![
        ("followed: spells over the bars", lines(above)),
        ("followed: tips", lines((0..PLAYERS as u8).map(tip).collect())),
        ("followed: numbers over the heads", lines(numbers)),
        ("followed: new levels", lines(levels)),
        ("followed: gold", lines((0..PLAYERS as u8).flat_map(gold).collect())),
        ("followed: the lanes", lane),
        ("followed: the fight", fight),
        ("followed: between two attacks", lines(swings)),
        ("followed: feet of the circles", feet),
        ("followed: words beside them", lines(words)),
        ("followed: how big the fight is", format!("{others}")),
        ("followed: looks of spells", lines(stage.effects.iter().map(|e| format!("{e:?}")).collect())),
    ]
}
