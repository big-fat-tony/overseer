//! WORN=name,name: looks only at the moments of certain states and casts, by how the game's own names begin, in small letters. For new looks, which the usual moments
//! hardly meet. That is no check of all the rest.
use ovr_player::format::*;
use ovr_player::Replay;

/// So long after a state is over its look may still be there (ms).
const AFTER: Ms = 600;

fn names() -> Option<Vec<String>> {
    Some(std::env::var("WORN").ok()?.split(',').map(str::to_lowercase).collect())
}
/// Whenever the other team loses or finds the one who wears it, as each blow falls meanwhile, and as it begins, in its middle and as it ends: at most `most`,
/// the first of these before the others. None: not asked for.
pub fn moments(r: &Replay, parts: &[Segment], more: &[Section], most: usize) -> Option<Vec<Ms>> {
    let names = names()?;
    let is = |n: &str| names.iter().any(|x| n.to_lowercase().starts_with(x));
    let (mut all, mut first, mut found) = (vec![], vec![], std::collections::BTreeMap::<String, (usize, usize, Option<Ms>)>::new());
    for l in more.iter().filter_map(|s| if let Section::Lasting(l) = s { Some(l) } else { None }) {
        for (h, e) in l.on.iter().enumerate().flat_map(|(h, on)| on.iter().map(move |e| (h, e))).filter(|(_, e)| is(&l.names[usize::from(e.name)])) {
            let others = if h < 5 { Team::Red } else { Team::Blue };
            let seen = |t: Ms| r.visible_to(Some(others), h as Who, t.into());
            all.extend([e.t + 60, e.t + e.t1.saturating_sub(e.t) / 2, e.t1.saturating_sub(60), e.t1 + 80]);
            let turns: Vec<Ms> = (e.t..e.t1 + AFTER).step_by(20).filter(|t| seen(*t) != seen(t + 20)).collect();
            first.extend(turns.iter().flat_map(|t| [t.saturating_sub(40), t + 60, t + 250]));
            let blows = parts.iter().filter_map(|s| s.champions.get(h)).flat_map(|c| &c.attacks).filter_map(|a| a.hit).filter(|t| (e.t..e.t1 + AFTER).contains(t));
            all.extend(blows.flat_map(|t| [t + 60, t + 250]));
            let n = found.entry(l.names[usize::from(e.name)].clone()).or_default();
            *n = (n.0 + 1, n.1 + usize::from(!turns.is_empty()), n.2.or(turns.first().map(|t| t + 60)));
        }
    }
    for c in parts.iter().flat_map(|s| &s.casts).filter(|c| is(&c.spell)) {
        all.extend([80, 300, 800].map(|a| c.t + a));
        found.entry(format!("cast {}", c.spell)).or_default().0 += 1;
    }
    eprintln!("worn: {found:?} (how often, how often lost or found meanwhile, and one of those moments)");
    let thin = |mut v: Vec<Ms>, most: usize| {
        v.sort_unstable();
        v.dedup();
        let n = most.min(v.len());
        (0..n).map(|i| v[i * v.len() / n]).collect::<Vec<_>>()
    };
    let mut out = thin(first, most);
    out.extend(thin(all, most - out.len()));
    Some(out)
}
