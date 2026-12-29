//! What sounds, and that nothing sounds out of the dark.
use super::*;
use crate::heard::{heard, Heard};
use ovr_league::sounds::Kind as Sound;

fn over(r: &Replay, view: Option<Team>, since: f64, t: f64) -> Vec<Heard> {
    heard(r, &timings(), view, since, t)
}
fn short(all: &[Heard]) -> Vec<(f64, Sound, &str)> {
    all.iter().map(|h| (h.t, h.kind, &*h.spell)).collect()
}
#[test]
fn an_attack_begins_leaves_and_lands_and_each_is_heard_once() {
    let r = game();
    let all: Vec<Heard> = (0..60).flat_map(|i| over(&r, None, i as f64 * 100., (i + 1) as f64 * 100.)).filter(|h| h.by == 0).collect();
    let v = short(&all);
    assert_eq!(v.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), [(1000., Sound::Cast), (1400., Sound::Flight), (1900., Sound::Hit), (4000., Sound::Cast)]);
    assert_eq!(v[3].2, "testq");
    // (a blow sounds where it lands)
    assert_eq!((all[0].at, all[2].at), ([0., 0.], [0., 800.]));
    assert!(over(&r, None, 1000., 1000.).is_empty() && over(&r, None, 1500., 1000.).is_empty());
}
