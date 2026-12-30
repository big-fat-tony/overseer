//! Casts with the same name that look different: the second and third press of a spell that goes on, a leap or a stab, a tap or a throw. The replay
//! names them all alike; the cooldowns it sends with them, and whether the champion leaps, tell which one it is.
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::effects::{Effects, On};
use ovr_scene::{name_and, name_hash};

/// A cooldown so close to a press, in milliseconds, was sent with it.
const WITH: Ms = 12;
/// What is given back for a tap comes this soon after the press; a leap begins as soon.
const SOON: Ms = 600;
/// Presses that belong together are looked for so far back, in steps of what the replay can be asked for at once.
const STEP: Ms = 3000;
const STEPS: Ms = 4;

/// The cooldowns sent with the press at `t`: how long each takes. `all`: (sent, ready), by time.
fn with(all: &[(Ms, Ms)], t: Ms) -> impl Iterator<Item = Ms> + '_ {
    all.iter().filter(move |c| c.0.abs_diff(t) <= WITH).map(|c| c.1.saturating_sub(c.0))
}
/// Which press the last of `presses` is, by time: 1 begins the spell anew. A spell goes on after a press that sends a short wait besides its whole
/// cooldown, until a cooldown begins by itself.
fn number(presses: &[Ms], all: &[(Ms, Ms)]) -> u32 {
    let goes_on = |t: Ms| {
        let long = with(all, t).max().unwrap_or(0);
        with(all, t).any(|x| x > 0 && x < long / 2)
    };
    let (mut n, mut before) = (1, None);
    for &t in presses {
        let same = before.is_some_and(|b: Ms| goes_on(b) && !all.iter().any(|c| c.0 > b + WITH && c.0 + WITH < t));
        n = if same { n + 1 } else { 1 };
        before = Some(t);
    }
    n
}
/// Whether a part of the cooldown was given back right after the press at `t`.
fn tapped(all: &[(Ms, Ms)], t: Ms) -> bool {
    let long = with(all, t).max().unwrap_or(0);
    all.iter().any(|c| c.0 > t + WITH && c.0 < t + SOON && c.1 < t + long * 3 / 4)
}
/// The presses of the spell of `c`, by time, from a while before `t` until then.
fn presses(r: &Replay, c: &Cast, t: Ms) -> Vec<Ms> {
    let steps = (0..STEPS).filter_map(|k| t.checked_sub(k * STEP));
    let mut v: Vec<Ms> = steps.flat_map(|t| r.casts(t.into(), STEP)).filter(|x| x.by == c.by && x.slot == c.slot && x.spell == c.spell).map(|x| x.t).collect();
    v.sort_unstable();
    v.dedup();
    v
}
fn cooldowns(r: &Replay, c: &Cast) -> Vec<(Ms, Ms)> {
    let all = r.tables().and_then(|x| x.players.get(c.by as usize)).map_or(&[][..], |p| &p.cooldowns);
    let from = all.partition_point(|x| x.0 + STEP * STEPS + SOON < c.t);
    all[from..].iter().take_while(|x| x.0 < c.t + STEP * STEPS).filter(|x| x.1 == c.slot).map(|x| (x.0, x.2)).collect()
}
/// Under which name the look of a cast is found: that of its own kind ("spell#2", "spell#leap", "spell#spin", "spell#tap"), where the file has one, else the spell's.
pub fn what(r: &Replay, e: &Effects, c: &Cast, on: On) -> u32 {
    let spell = name_hash(&c.spell);
    let own = |what: &str| Some(name_and(name_and(spell, "#"), what)).filter(|w| !e.of(*w, on).is_empty());
    let leaps = || r.champion_body(c.by, (c.t + SOON / 2).into()).is_some_and(|b| b.c.dashes.iter().any(|d| d.0 + SOON / 12 >= c.t && d.0 <= c.t + SOON));
    let later = || own("3").or(own("2")).and_then(|_| own(&number(&presses(r, c, c.t), &cooldowns(r, c)).to_string()));
    let tap = || own("tap").filter(|_| tapped(&cooldowns(r, c), c.t));
    // (pressed while a dash runs already)
    let spins = || own("spin").filter(|_| crate::spells::in_dash(r, c).is_some());
    later().or_else(spins).or_else(|| own("leap").filter(|_| leaps())).or_else(tap).unwrap_or(spell)
}
/// When the next press of the same spell ended what this one shows; only where that one has a look of its own.
pub fn next(r: &Replay, e: &Effects, c: &Cast, t: f64) -> Option<f64> {
    if e.of(name_and(name_hash(&c.spell), "#2"), On::Casts).is_empty() {
        return None;
    }
    let all = presses(r, c, t.max(0.) as Ms);
    let next = all.partition_point(|x| *x <= c.t);
    let until = all.get(next)?;
    (number(&all[..=next], &cooldowns(r, c)) > 1).then_some((*until).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presses_are_counted_until_the_spell_is_over() {
        // (three presses with a short wait after the first two, then a new one)
        let all = [(1000, 14_000), (1003, 1253), (2100, 15_100), (2100, 2350), (3200, 16_200), (3203, 3203), (3240, 14_000), (14_500, 27_500)];
        let n = |presses: &[Ms]| number(presses, &all);
        assert_eq!([n(&[1000]), n(&[1000, 2100]), n(&[1000, 2100, 3200]), n(&[1000, 2100, 3200, 14_500])], [1, 2, 3, 1]);
        // (it ran out: the cooldown began by itself)
        assert_eq!(number(&[1000, 5000], &[(1000, 14_000), (1000, 1250), (4800, 14_000), (5000, 18_000)]), 1);
        assert_eq!(number(&[1000, 9000], &[(1000, 8000), (9000, 16_000)]), 1);
        assert_eq!(number(&[1000, 9000], &[]), 1);
    }
    #[test]
    fn a_tap_gets_a_part_back() {
        assert!(tapped(&[(1000, 12_000), (1130, 5500)], 1000));
        assert!(!tapped(&[(1000, 12_000)], 1000));
        assert!(!tapped(&[(1000, 12_000), (1130, 12_000)], 1000));
        assert!(!tapped(&[(1000, 12_000), (3000, 5500)], 1000));
    }
}
