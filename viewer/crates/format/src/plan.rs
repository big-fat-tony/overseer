//! What came of an advice is told once it is over, never beside the advice itself.
use crate::types::*;
use std::{format, vec, vec::Vec};

/// How long what came of a stretch is told.
const TOLD: Ms = 8000;
/// The coach's older files, and games written before 27 December 2026, do not say from when on it is known: a death or a recall may count some seconds after the stretch.
const KNOWN_BY: Ms = 10_000;

/// What he did in a stretch, and how that went, moves to the rows after it: beside the advice itself it would say what is still to come. `rows`
/// with the time from which it is known.
pub fn afterwards(rows: Vec<(Advice, Option<Ms>)>) -> Vec<Advice> {
    let mut over: Vec<Advice> = vec![];
    let (mut last, mut plan) = (None::<Advice>, vec![]);
    for (mut a, known) in rows {
        let (did, mark) = (a.did.take(), std::mem::replace(&mut a.mark, Mark::None));
        if let Some(did) = did {
            let from = known.unwrap_or(a.t1 + KNOWN_BY).max(a.t1);
            let whole = Advice { mark, did: Some(did), ..a.clone() };
            // (one stretch can be several rows: the reason or what comes next changes)
            match over.last_mut().filter(|_| last.as_ref().is_some_and(|l| (l.t1, &l.now, &l.did, l.mark) == (whole.t, &whole.now, &whole.did, whole.mark))) {
                Some(o) => o.t = o.t.max(from),
                None => over.push(Advice { t: from, ..whole.clone() }),
            }
            last = Some(whole);
        }
        plan.push(a);
    }
    over.sort_by_key(|o| o.t);
    for i in 0..over.len() {
        over[i].t1 = (over[i].t + TOLD).min(over.get(i + 1).map_or(Ms::MAX, |n| n.t));
    }
    let mut out = vec![];
    for a in plan {
        let mut t = a.t;
        while t < a.t1 {
            let now = over.iter().find(|o| o.t <= t && t < o.t1);
            let next = now.map(|o| o.t1).or(over.iter().map(|o| o.t).find(|x| *x > t)).map_or(a.t1, |x| x.min(a.t1));
            out.push(Advice {
                t,
                t1: next,
                mark: now.map_or(Mark::None, |o| o.mark),
                did: now.and_then(|o| Some(format!("{}. {}", o.now, o.did.as_ref()?))),
                ..a.clone()
            });
            t = next;
        }
    }
    out
}

/// Games written before `afterwards` was, have what came of an advice beside it: puts it where it belongs. Others stay as they are.
pub fn set_right(plan: Vec<Advice>) -> Vec<Advice> {
    // (`afterwards` begins with the advice it is about)
    let told = |did: &str| plan.iter().any(|a| did.strip_prefix(a.now.as_str()).is_some_and(|x| x.starts_with(". ")));
    let mut did = plan.iter().filter_map(|a| a.did.as_deref()).peekable();
    if did.peek().is_none() || did.any(told) {
        return plan;
    }
    afterwards(plan.into_iter().map(|a| (a, None)).collect())
}
