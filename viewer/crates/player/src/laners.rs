//! What each of the four in the bottom lane wants to do, and for a moment how the thing before went, for the words beside them. All of it is the coach's
//! card for everybody (`Spoken`): what each one's own team knew, and what came of an advice only once it is over.
//! Of an enemy it is said only while one's own team sees them, and nothing that would tell what they alone know.
use crate::more::team_of;
use crate::Replay;
use ovr_format::*;

/// So long it says how the thing before went.
const TOLD: Ms = 3000;
/// An enemy within this of theirs that nobody sees may be the reason for what they want to do.
const NEAR: f64 = 3000.;
/// How often it is asked whether somebody was seen all the while.
const LOOKS: Ms = 500;
/// Only their team knows whom it sees.
const THEIRS: [&str; 2] = ["Step back, their jungler is close", "Step back, they are more than you"];

/// What came of the advice before: "3 of 4 last hits".
#[derive(Clone, Debug, PartialEq)]
pub struct Came {
    pub mark: Mark,
    pub says: String,
}

impl Replay {
    /// Those who play in the bottom lane, if the file says so.
    pub fn laners(&self) -> impl Iterator<Item = u8> + '_ {
        self.ranks().of.iter().filter(|r| ["bot", "support"].contains(&r.role.as_str())).map(|r| r.player)
    }
    /// What `p` wants to do, if it is that: that a dragon comes soon is news for all, and stands in the side panel.
    pub fn wants(says: &str) -> bool {
        !says.ends_with(" soon")
    }
    /// May the words of `p` stand beside them for somebody of `team`?
    pub fn may_tell(&self, team: Option<Team>, p: u8, t: Ms) -> bool {
        if team.is_none_or(|x| x == team_of(p)) {
            return true;
        }
        let all = self.champions(f64::from(t));
        let Some(it) = all.iter().find(|c| c.player == p) else { return false };
        let hidden = |c: &crate::ChampionNow| {
            team_of(c.player) == team_of(p) && !c.dead && !c.seen_by_enemy && (c.at[0] - it.at[0]).hypot(c.at[1] - it.at[1]) < NEAR
        };
        !all.iter().any(hidden) && self.advice(Some(p), t).is_none_or(|a| !THEIRS.contains(&a.now.as_str()))
    }
    /// How the advice before went, for a moment after it. Of an enemy only if `team` saw them all the while.
    pub fn came(&self, team: Option<Team>, p: u8, t: Ms) -> Option<Came> {
        let a = self.advice(Some(p), t)?;
        // (the last that has something to say, which may have been followed by another one since)
        let plan = self.plan(Some(p));
        let i = plan.iter().rposition(|x| x.t <= a.t && t < x.t + TOLD && x.did.is_some())?;
        let (head, rest) = plan[i].did.as_deref()?.split_once(". ")?;
        let says = brief(plan[i].mark, rest)?;
        let began = plan[..i].iter().rfind(|x| x.now == head).map_or(plan[i].t, |x| x.t);
        let seen = || (began..=plan[i].t).step_by(LOOKS as usize).all(|t| self.visible_to(team, p.into(), f64::from(t)));
        (team.is_none_or(|x| x == team_of(p)) || seen()).then_some(Came { mark: plan[i].mark, says })
    }
}

/// "You got 3 of the 4 last hits you could have had, you recalled." as "3 of 4 last hits, recalled". None: nothing worth a word.
fn brief(mark: Mark, rest: &str) -> Option<String> {
    let share = |s: &str| if s == "nothing" { "0%".into() } else { s.to_string() };
    let part = |s: &str| -> Option<String> {
        let s = s.strip_prefix("You ").or(s.strip_prefix("you "))?;
        if let Some(hits) = s.strip_prefix("got ").and_then(|s| s.strip_suffix(" last hits you could have had")) {
            return Some(format!("{} last hits", hits.replace(" of the ", " of ")));
        }
        if let Some((dealt, took)) = s.strip_prefix("hit them for ").and_then(|s| s.split_once(" and took ")) {
            // (only hit, and still good: that asks for more words than there is room for)
            return (mark != Mark::Good || dealt != "nothing").then(|| format!("dealt {}, took {}", share(dealt), share(took)));
        }
        if s == "stayed" {
            return Some("did not go home".into());
        }
        let plain = s == "recalled" || s == "hit neither of them";
        (plain || s.starts_with("died at ")).then(|| s.split(" at ").next().unwrap_or(s).into())
    };
    let all: Vec<String> = rest.trim_end_matches('.').split(", ").filter_map(part).collect();
    (!all.is_empty() && mark != Mark::None).then(|| all.join(", "))
}

/// An advice as it is said about somebody else: "you" would be the reader.
pub fn of_another(says: &str) -> String {
    let says = match says.strip_prefix("You have ") {
        Some(rest) => format!("Has {rest}"),
        None => says.to_string(),
    };
    says.replace("they are more than you", "outnumbered").replace("their jungler", "the jungler").replace("Keep your distance", "Keep away").replace(" your ", " the ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_it_went_in_a_few_words() {
        let b = |mark, s| brief(mark, s);
        assert_eq!(b(Mark::Good, "You got 3 of the 4 last hits you could have had, you recalled.").as_deref(), Some("3 of 4 last hits, recalled"));
        assert_eq!(b(Mark::Bad, "You were hit by it at 1:34, you hit them for nothing and took 13%.").as_deref(), Some("dealt 0%, took 13%"));
        assert_eq!(b(Mark::Bad, "You were hit by it at 1:34, you died at 1:36.").as_deref(), Some("died"));
        assert_eq!(b(Mark::Unsure, "You hit neither of them.").as_deref(), Some("hit neither of them"));
        assert_eq!([b(Mark::Good, "Nothing happened."), b(Mark::Good, "You hit them for nothing and took 11%."), b(Mark::None, "You stayed.")], [None, None, None]);
    }
    #[test]
    fn said_about_somebody_else() {
        let says = ["Stay behind your minions", "You have time to push or trade", "Step back, they are more than you", "Step back, their jungler is close", "Keep your distance"].map(of_another);
        assert_eq!(says, ["Stay behind the minions", "Has time to push or trade", "Step back, outnumbered", "Step back, the jungler is close", "Keep away"]);
    }

    /// 3 and 8 stand in the lane; the enemy is seen in `seen`, and their jungler, 6, is `at`, never seen.
    fn game(seen: Vec<(Ms, Ms)>, at: i16) -> Replay {
        let who = |i: usize| Champion {
            places: Places::new(&[if i == 6 { [at, 1000] } else { [1000, 1000] }; 301]),
            seen: match i {
                8 => seen.clone(),
                6 => vec![],
                _ => vec![(0, SEGMENT_MS)],
            },
            ..Default::default()
        };
        let advice = |t, t1, now: &str, did: Option<&str>| Advice { t, t1, now: now.into(), why: String::new(), next: None, mark: if did.is_some() { Mark::Good } else { Mark::None }, did: did.map(Into::into) };
        let plan = vec![advice(1000, 5000, "Play the wave", None), advice(5000, 9000, "Back off", Some("Play the wave. You got 1 of the 1 last hits you could have had.")), advice(9000, 12_000, THEIRS[0], None)];
        let coach = Coach { plan, ..Default::default() };
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], pov: Some(3), ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let b = write(&meta, &tables, Some(&coach), None, &[Segment { champions: (0..10).map(who).collect(), ..Default::default() }]);
        let mut r = Replay::default();
        r.push(&with_spoken(b, &Spoken { of: vec![Notes { player: 8, coach, ..Default::default() }] })).unwrap();
        r
    }
    #[test]
    fn of_an_enemy_only_what_was_seen() {
        let blue = Some(Team::Blue);
        let r = game(vec![(0, 20_000)], 9000);
        assert_eq!([2000, 10_000, 25_000].map(|t| r.may_tell(blue, 8, t)), [true, false, false], "not whom they see, and not out of sight");
        assert!(!game(vec![(0, 20_000)], 3000).may_tell(blue, 8, 2000), "their jungler is near, and nobody sees him");
        assert!(r.may_tell(blue, 3, 10_000), "one's own team says all");
        assert_eq!([4999, 5000, 7999, 8000].map(|t| r.came(blue, 8, t).map(|c| c.says)), [None, Some("1 of 1 last hits".into()), Some("1 of 1 last hits".into()), None]);
        assert_eq!(game(vec![(0, 2000), (4000, 20_000)], 9000).came(blue, 8, 6000), None, "out of sight for a while");
    }
    #[test]
    fn with_one_teams_eyes() {
        let mut r = game(vec![(0, 20_000)], 9000);
        r.look_with(Some(Team::Blue));
        assert!(r.came(Some(Team::Blue), 3, 6000).is_some() && r.came(Some(Team::Blue), 8, 6000).is_none(), "theirs are kept, as in the notes");
        assert_eq!(r.headline(8, 2000, &mut |_| crate::plan::May::Yes), None);
    }
}
