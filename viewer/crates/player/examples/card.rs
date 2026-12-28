//! Do the words of the fight card agree with its table, and with the picture? Everybody's card in every game, four times a second; each kind of
//! disagreement with how often and a few places. cargo run --release -p ovr-player --example card -- GAME.ovr ...
use ovr_format::*;
use ovr_player::fight::*;
use ovr_player::Replay;
use std::collections::BTreeMap;

const STEP: usize = 250;
const TOOLS: [&str; 9] = ["Q", "W", "E", "R", "Ignite", "Heal", "Barrier", "Exhaust", "Cleanse"];

/// What is wrong on this card at `t`, by what it says in so many words.
fn wrong(r: &Replay, f: &Fight, me: u8, t: Ms) -> Vec<&'static str> {
    let name = |p: u8| r.meta().unwrap().players[usize::from(p)].name.clone();
    let mut out = vec![];
    if !settled(f) {
        return out;
    }
    let all = || f.sides.iter().flatten();
    let of = |n: &str| all().find(|x| if n == "You" || n == "Your" { x.player == me } else { name(x.player) == n });
    let fights = |i: usize| f.sides[i].iter().filter(|x| x.does == Does::Fights).count();
    let mut add = |bad: bool, what| {
        if bad {
            out.push(what)
        }
    };
    let (head, says) = (title(f), reason(f, t));
    let win = if head.ends_with("winning") {
        1.
    } else if head.ends_with("losing") {
        -1.
    } else {
        0.
    };
    add(win * balance(f) < 0., "the word and the bar point to different sides");
    // the reason
    if let Some((us, them)) =
        says.rsplit_once(' ').and_then(|(l, b)| Some((l.strip_suffix(" against")?.rsplit(' ').next()?.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
    {
        add([us, them] != [fights(0), fights(1)], "\"4 against 2\" is not who fights in the table");
        add((us > them) != says.starts_with("You"), "more people on the wrong side");
        add(win != 0. && (us > them) != (win > 0.), "more people named for the side that loses");
    }
    if let Some((who, _)) = says.split_once(" at ").filter(|_| says.ends_with('%')) {
        let who = of(who.trim_end_matches(" are"));
        add(who.is_none(), "somebody named who is not in the table");
        add(
            who.is_some_and(|x| {
                says.rsplit(' ').nth(1).and_then(|n| n.parse::<f64>().ok()).is_none_or(|n| (n - 100. * f64::from(x.hp) / f64::from(x.hp_max)).abs() > 1.)
            }),
            "another health than in the table",
        );
        // (low health decides against his side, not for it)
        add(who.is_some_and(|x| win != 0. && ((x.player < 5) == (me < 5)) == (win > 0.)), "low health named of the side that wins");
    }
    if let Some(who) = says.strip_suffix(" gets there too late").or(says.strip_suffix(" get there too late")) {
        add(of(who).is_none_or(|x| x.does != Does::Late), "\"gets there too late\", but the table has them in the fight");
    }
    if let Some((who, left)) = says.split_once(" down, ") {
        let (left, (who, what)) = (left.trim_end_matches(" s").parse::<u32>().unwrap_or(0), who.rsplit_once(' ').unwrap_or((who, "")));
        if TOOLS.contains(&what) {
            let row = of(who).and_then(|x| x.ready.iter().map(|k| tool(k, t)).find(|k| k.0.split(' ').next() == Some(what)));
            add(row.is_none(), "an ability is down that the table does not have");
            add(row.as_ref().is_some_and(|k| k.1), "an ability is down that the table has ready");
            add(
                row.is_some_and(|k| {
                    !k.1 && !k.0.ends_with("mana") && k.0.split(' ').nth(1).and_then(|n| n.parse::<u32>().ok()).is_none_or(|n| n.abs_diff(left) > 1)
                }),
                "back in other seconds than in the table",
            );
        }
    }
    for (end, does) in [(" gets there late", Does::Fights), (" get there late", Does::Fights), (" leaves", Does::Leaves), (" leave", Does::Leaves)] {
        add(says.strip_suffix(end).is_some_and(|who| of(who).is_none_or(|x| x.does != does)), "late or leaving, and the table says something else");
    }
    // who dies
    for (i, (line, falls)) in times(f, Some(me), &name).iter().zip(f.falls).enumerate() {
        if let Some(p) = falls {
            let dies = f.sides[1 - i].iter().find(|x| x.player == p);
            add(dies.is_none(), "kills somebody who is not in the table");
            add(dies.is_some_and(|x| damage(f, x) == "leaves"), "kills somebody who \"leaves\"");
            add(fights(i) == 0, "a kill by a side of which nobody fights");
            let hurts: u32 = f.sides[i].iter().filter(|x| x.does != Does::Leaves).map(|x| u32::from(x.damage)).sum();
            add(dies.is_some_and(|x| hurts * 10 < u32::from(x.hp) * 8), "kills somebody with less damage than they have health (by more than a fifth)");
            let faster = if i == 0 { f.kill } else { f.die };
            add(faster >= 1200, "a kill in a time that means none");
            add(line.contains("nobody"), "kills nobody and somebody");
        }
        add(
            line.starts_with("You ") && falls.is_some() && of("You").is_some_and(|x| x.does != Does::Fights),
            "\"you kill\", but you do not fight in the table",
        );
    }
    let now = r.champions(f64::from(t));
    let alive = |p: u8| now.iter().any(|c| c.player == p && !c.dead);
    add(all().any(|x| !alive(x.player)), "somebody dead is in the table");
    add(all().any(|x| x.does == Does::Fights && x.damage == 0), "fights and does no damage");
    add(f.gone.iter().any(|p| all().any(|x| x.player == *p)), "\"not counted\", but in the table");
    add(f.gone.iter().any(|p| !alive(*p)), "\"not seen, not counted\" is dead");
    add(f.gone.iter().any(|p| now.iter().any(|c| c.player == *p && c.seen_by_enemy)), "\"not seen\" is in sight");
    add(f.unseen.iter().any(|p| now.iter().any(|c| c.player == *p && c.seen_by_enemy)), "\"as last seen\" is in sight");
    add(f.unseen.iter().any(|p| !all().any(|x| x.player == *p)), "\"as last seen\" is not in the table");
    let hidden =
        |x: &&Fighter| (x.player < 5) != (me < 5) && !f.unseen.contains(&x.player) && r.last_sight(x.player, t).is_none_or(|l| t.saturating_sub(l) > 1500);
    add(all().any(|x| hidden(&x)), "out of sight for 1.5 s, and it is not said");
    out
}

fn main() {
    let (mut all, mut cards, mut games) = (BTreeMap::<&str, (usize, Vec<String>)>::new(), 0, 0);
    for f in std::env::args().skip(1) {
        let mut r = Replay::default();
        r.push(&std::fs::read(&f).expect("a file")).expect("a replay");
        games += 1;
        for me in 0..10u8 {
            for t in (0..r.end()).step_by(STEP) {
                let Ok(Some(f)) = r.fight_card(Some(me), t) else { continue };
                cards += usize::from(settled(&f));
                for w in wrong(&r, &f, me, t) {
                    let e = all.entry(w).or_default();
                    e.0 += 1;
                    let m = r.meta().unwrap();
                    // (one a game and player: the next moments are the same)
                    if e.1.last().is_none_or(|l| !l.starts_with(&format!("{} {} ", m.game, m.players[usize::from(me)].name))) {
                        e.1.push(format!(
                            "{} {} {:.2} s: {} | {:?} | {}",
                            m.game,
                            m.players[usize::from(me)].name,
                            f64::from(t) / 1000.,
                            title(&f),
                            times(&f, Some(me), &|p| m.players[usize::from(p)].name.clone()),
                            reason(&f, t)
                        ));
                    }
                }
            }
        }
    }
    println!("{games} games, {cards} moments with a card that says who wins");
    for (what, (n, at)) in &all {
        println!("{n:>7} ({:.2} %) {what}", 100. * *n as f64 / cards.max(1) as f64);
        at.iter().step_by((at.len() / 3).max(1)).take(3).for_each(|a| println!("          {a}"));
    }
}
