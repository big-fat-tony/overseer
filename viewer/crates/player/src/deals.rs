//! What was bought and sold, read from the changes of the items a player carries. The replay tells only what lies in which slot; what an item costs
//! and whether the shop has it at all comes from outside (`Ware`), because it is not in the file.
use ovr_format::Ms;

/// What has to be known of an item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ware {
    /// The shop sells it, and not for nothing: no gift, reward or upgrade that comes by itself.
    pub bought: bool,
    /// The shop gives gold for it.
    pub sells: bool,
    /// Used up: a potion, a ward, an elixir. Nobody can tell from the slots whether it was used or sold.
    pub consumed: bool,
    /// Nothing more is made of it.
    pub finished: bool,
    /// Worth nothing at all: the mark of a quest, a trinket.
    pub free: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deal {
    pub t: Ms,
    pub player: u8,
    pub item: u32,
    pub count: u16,
    pub sold: bool,
    pub finished: bool,
}

/// The shop takes back what was bought or sold as long as the player stays there: 99 of 100 times within 25 seconds.
const UNDO_MS: Ms = 35_000;
/// What is used up is taken back at once, or it was used.
const UNDO_CONSUMED_MS: Ms = 6_000;
/// Parts bought on the same visit as what is made of them.
const VISIT_MS: Ms = 60_000;
/// One item after the other of the same kind: told as one.
const SAME_MS: Ms = 3_000;
/// Slot of the recall, which is an item too.
const RECALL: u8 = 7;

type Pile = Vec<(u32, u16)>;
/// One click in the shop: what came, what went.
struct Click {
    t: Ms,
    came: Pile,
    went: Pile,
    sold: bool,
}

/// What `a` has more of than `b`.
fn more(a: &Pile, b: &Pile) -> Pile {
    let of = |p: &Pile, i: u32| p.iter().filter(|x| x.0 == i).map(|x| x.1).sum::<u16>();
    let mut ids: Vec<u32> = a.iter().map(|x| x.0).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter().map(|i| (i, of(a, i).saturating_sub(of(b, i)))).filter(|x| x.1 > 0).collect()
}

/// All deals of a player, by time. `rows`: the player's `PlayerTable::items`. An item `ware` knows nothing of is never told.
/// What was taken back is not told at all, nor are parts that went into something else on the same visit.
pub fn deals(player: u8, rows: &[(Ms, u8, Option<u32>, u16)], ware: impl Fn(u32) -> Option<Ware>) -> Vec<Deal> {
    let ware = |i: u32| ware(i).unwrap_or(Ware { free: true, ..Default::default() });
    let mut slots: Vec<(u8, u32, u16)> = vec![];
    let mut clicks: Vec<Click> = vec![];
    for now in rows.chunk_by(|a, b| a.0 == b.0) {
        let t = now[0].0;
        let pile = |s: &[(u8, u32, u16)]| -> Pile { s.iter().filter(|x| !ware(x.1).free).map(|x| (x.1, x.2)).collect() };
        let before = pile(&slots);
        for (_, slot, item, count) in now.iter().filter(|r| r.1 != RECALL) {
            slots.retain(|s| s.0 != *slot);
            slots.extend(item.map(|i| (*slot, i, (*count).max(1))));
        }
        let after = pile(&slots);
        // (things that only changed places are in neither)
        let (came, went) = (more(&after, &before), more(&before, &after));
        // what somebody has when the game begins was not bought before our eyes
        if t == 0 || came.is_empty() && went.is_empty() {
            continue;
        }
        let used = came.iter().chain(&went).all(|x| ware(x.0).consumed);
        let back = match (used, came.is_empty() || went.is_empty()) {
            (true, _) => UNDO_CONSUMED_MS,
            (_, true) => UNDO_MS,
            // (parts that come back out of an item: nothing else does that)
            _ => Ms::MAX,
        };
        if let Some(i) = clicks.iter().rposition(|c| t - c.t <= back && c.came == went && c.went == came) {
            clicks.remove(i);
        } else if came.iter().any(|x| ware(x.0).bought) {
            clicks.push(Click { t, came, went, sold: false });
        } else if came.is_empty() && went.iter().any(|x| ware(x.0).sells && !ware(x.0).consumed) {
            clicks.push(Click { t, came, went, sold: true });
        }
    }
    let mut out: Vec<Deal> = vec![];
    for c in &clicks {
        if !c.sold {
            for (item, count) in &c.went {
                let mut left = *count;
                for d in out.iter_mut().rev().take_while(|d| c.t - d.t <= VISIT_MS).filter(|d| d.item == *item && !d.sold) {
                    let n = left.min(d.count);
                    (d.count, left) = (d.count - n, left - n);
                }
            }
        }
        for (item, count) in if c.sold { &c.went } else { &c.came } {
            let w = ware(*item);
            if if c.sold { !w.sells || w.consumed } else { !w.bought } {
                continue;
            }
            match out.iter_mut().rev().take_while(|d| c.t - d.t <= SAME_MS).find(|d| d.item == *item && d.sold == c.sold && d.count > 0) {
                Some(d) => d.count += count,
                None => out.push(Deal { t: c.t, player, item: *item, count: *count, sold: c.sold, finished: w.finished }),
            }
        }
    }
    out.retain(|d| d.count > 0);
    out
}
/// Those of `all` (by time) to be told at `t`: of the last `keep` milliseconds, and none from before `since`, where the last jump in time went.
pub fn fresh(all: &[Deal], since: Ms, t: Ms, keep: Ms) -> &[Deal] {
    let from = all.partition_point(|d| d.t <= since || d.t + keep <= t);
    &all[from..all.partition_point(|d| d.t <= t).max(from)]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWORD: u32 = 1;
    const PHAGE: u32 = 2;
    const CLEAVER: u32 = 3;
    const POTION: u32 = 4;
    const QUEST: u32 = 5;
    const TEAR_FULL: u32 = 6;
    const TRINKET: u32 = 7;
    const RECALL_ITEM: u32 = 8;
    fn ware(i: u32) -> Option<Ware> {
        let part = Ware { bought: true, sells: true, ..Default::default() };
        Some(match i {
            SWORD | PHAGE => part,
            CLEAVER => Ware { finished: true, ..part },
            POTION => Ware { consumed: true, ..part },
            QUEST | TRINKET => Ware { free: true, ..Default::default() },
            TEAR_FULL | RECALL_ITEM => Ware { sells: true, ..Default::default() },
            _ => return None,
        })
    }
    /// (time, item, count, sold)
    fn told(rows: &[(Ms, u8, Option<u32>, u16)]) -> Vec<(Ms, u32, u16, bool)> {
        deals(0, rows, ware).iter().map(|d| (d.t, d.item, d.count, d.sold)).collect()
    }

    #[test]
    fn buys_and_sells() {
        assert_eq!(told(&[(9000, 0, Some(SWORD), 1), (400_000, 0, None, 0)]), [(9000, SWORD, 1, false), (400_000, SWORD, 1, true)]);
        assert_eq!(told(&[(9000, 0, Some(POTION), 1), (9200, 0, Some(POTION), 2)]), [(9000, POTION, 2, false)]);
    }
    #[test]
    fn only_what_the_parts_became() {
        // the sword was there for long, the phage is bought on the way
        let rows = [(9000, 0, Some(SWORD), 1), (300_000, 1, Some(PHAGE), 1), (302_000, 0, None, 0), (302_000, 1, None, 0), (302_000, 0, Some(CLEAVER), 1)];
        assert_eq!(told(&rows), [(9000, SWORD, 1, false), (302_000, CLEAVER, 1, false)]);
        assert!(deals(0, &rows, ware)[1].finished);
    }
    #[test]
    fn what_is_taken_back_was_never_bought() {
        assert_eq!(told(&[(9000, 0, Some(SWORD), 1), (12_000, 0, None, 0)]), []);
        // sold by mistake
        assert_eq!(told(&[(9000, 0, Some(SWORD), 1), (400_000, 0, None, 0), (402_000, 3, Some(SWORD), 1)]), [(9000, SWORD, 1, false)]);
        // the parts come back, however late; then they are told
        let rows = [(300_000, 0, Some(SWORD), 1), (301_000, 0, Some(PHAGE), 1), (341_000, 0, Some(SWORD), 1)];
        assert_eq!(told(&rows), [(300_000, SWORD, 1, false)]);
    }
    #[test]
    fn silent_when_nothing_is_bought() {
        // what is there at the start, quests, trinkets, the recall and what nobody knows
        assert_eq!(
            told(&[
                (0, 0, Some(SWORD), 1),
                (0, 8, Some(QUEST), 1),
                (9000, 6, Some(TRINKET), 1),
                (9000, 7, Some(RECALL_ITEM), 1),
                (9500, 7, None, 0),
                (9900, 4, Some(99), 1)
            ]),
            []
        );
        // used up; places changed; one thing turned into another by itself
        assert_eq!(told(&[(0, 0, Some(POTION), 2), (90_000, 0, Some(POTION), 1), (95_000, 0, None, 0)]), []);
        assert_eq!(told(&[(0, 0, Some(SWORD), 1), (0, 1, Some(PHAGE), 1), (50_000, 0, Some(PHAGE), 1), (50_000, 1, Some(SWORD), 1)]), []);
        assert_eq!(told(&[(0, 0, Some(PHAGE), 1), (700_000, 0, None, 0), (700_000, 0, Some(TEAR_FULL), 1)]), []);
    }
    #[test]
    fn a_jump_tells_nothing_old() {
        let d = |t| Deal { t, player: 0, item: SWORD, count: 1, sold: false, finished: false };
        let all = [d(1000), d(5000), d(6000), d(20_000)];
        let at = |since, t| fresh(&all, since, t, 4000).iter().map(|d| d.t).collect::<Vec<_>>();
        assert_eq!(at(0, 6000), [5000, 6000]);
        assert_eq!(at(5500, 6000), [6000]);
        assert_eq!((at(6000, 6000), at(0, 10_000), at(30_000, 21_000)), (vec![], vec![], vec![]));
    }
}
