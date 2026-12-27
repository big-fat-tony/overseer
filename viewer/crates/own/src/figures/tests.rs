use super::*;
use ovr_scene::stage::{Act, Actor};
use ovr_scene::MODEL_STRIDE;

const UNITS: &str = "sru_orderminionmelee sru_orderminionranged sru_orderminionsiege sru_orderminionsuper sru_chaosminionmelee sru_chaosminionranged \
    sru_chaosminionsiege sru_chaosminionsuper sru_blue sru_red sru_gromp sru_krug sru_krugmini sru_krugminimini sru_murkwolf sru_murkwolfmini sru_razorbeak \
    sru_razorbeakmini sru_crab sru_dragon_air sru_dragon_earth sru_dragon_fire sru_dragon_water sru_dragon_hextech sru_dragon_chemtech sru_dragon_elder \
    sru_baron sru_riftherald sru_horde sru_plant_health sru_plant_satchel sru_plant_vision yellowtrinket sightward jammerdevice bluetrinket \
    monkeykingclone annietibbers heimertyellow teemomushroom malzaharvoidling \
    monkeyking zedshadow syndrasphere jarvanivwall jarvanivstandard sru_horde_mini";

pub fn all() -> Vec<String> {
    let mut v: Vec<String> = CHAMPIONS.iter().flat_map(|c| c.1.split_whitespace()).flat_map(|n| [champion(n, false), champion(n, true)]).collect();
    v.extend(UNITS.split_whitespace().flat_map(|n| [Some(false), Some(true)].map(|r| unit(n, r).expect(n))));
    v.extend([Building::Turret, Building::Inhibitor, Building::Nexus].iter().flat_map(|b| [building(*b, false), building(*b, true)]));
    v.sort();
    v.dedup();
    v
}

#[test]
fn every_name_has_a_whole_model() {
    for name in all() {
        let m = model(&name).unwrap_or_else(|| panic!("{name} has no model"));
        let (vertices, indices) = (m.vertices.as_chunks::<MODEL_STRIDE>().0, m.indices.as_chunks::<2>().0);
        let triangles = indices.len() / 3;
        assert!((100..=1500).contains(&triangles), "{name}: {triangles} triangles");
        assert!(indices.iter().all(|i| (u16::from_le_bytes(*i) as usize) < vertices.len()), "{name}");
        assert!(vertices.iter().all(|v| (v[20] as usize) < m.skeleton.bones.len()), "{name}");
        assert!(m.vertices.len().is_multiple_of(MODEL_STRIDE) && m.parts.len() == 1 && m.parts[0].count as usize == indices.len(), "{name}");
        assert!(m.skeleton.bones.iter().enumerate().all(|(i, b)| b.parent.is_none_or(|p| (p as usize) < i)), "{name}");
        assert!(m.size.radius > 5. && m.size.tall > 40. && m.size.bar_height > 20., "{name}");
        let mut skin = vec![];
        m.skeleton.skin(&m.skeleton.rest(), &mut skin);
        assert!(skin.iter().all(|s| s.iter().zip([1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.]).all(|(a, b)| (a - b).abs() < 1e-3)), "{name}");
    }
}
#[test]
fn every_clip_that_is_asked_for() {
    let has = |m: &Model, n: &str| m.clip(name_hash(n)).is_some();
    let all_do = ["Idle1", "Run", "Attack1", "Attack2", "Crit", "Death", "Spawn"];
    for name in all() {
        let m = model(&name).unwrap();
        assert!(all_do.iter().all(|c| has(&m, c)), "{name}");
        // a loop ends where it began
        for (c, a) in m.clips.iter().zip(&m.animations).filter(|x| x.0.loops) {
            for t in a.tracks.iter().filter(|t| !t.turn.is_empty()) {
                let [p, q] = [t.turn[0], t.turn[t.turn.len() - 1]].map(|q| q.map(|x| x as f32 / 32767.));
                let same = p.iter().zip(&q).map(|(a, b)| a * b).sum::<f32>().abs();
                // (a crystal that has turned a third looks the same)
                assert!(same > 0.999 || (same - 0.5).abs() < 0.01, "{name} {:?} bone {}", c.name, t.bone);
            }
        }
    }
    let more = "Run_Fast Spell1 Spell2 Spell3 Spell4 Stunned Knockup Dash Recall Recall_Winddown Channel Respawn";
    for c in CLASSES {
        let m = model(&format!("own/{}_red", c.1)).unwrap();
        assert!(more.split_whitespace().all(|c| has(&m, c)), "{}", c.1);
    }
}
#[test]
fn numbers_go_with_the_clips() {
    let t = timings(["Ashe", "sru_blue", "own/turret_red", "sru_chaosminionranged", "Ashe"].map(String::from).into_iter());
    assert_eq!(t.characters.len(), 4);
    for (name, own) in [("ashe", "own/marksman_blue"), ("sru_blue", "own/sentinel"), ("own/turret_red", "own/turret_red")] {
        let (t, m) = (t.of(name).unwrap(), model(own).unwrap());
        for c in 0..m.clips.len() as u32 {
            let long = m.clip_seconds(c, &Actor::default());
            assert!((t.clip(m.clips[c as usize].id).unwrap() - long).abs() < 1e-3, "{name}");
        }
        assert!(t.pace(name_hash("Run")).unwrap() > 100.);
    }
    assert!(t.of("ashe").unwrap().attacks[0].missile.is_some() && t.of("sru_blue").unwrap().attacks[0].missile.is_none());
}
/// Where the sole of a foot is that stands on the ground goes back as fast as the pace says, and stays on the ground.
#[test]
fn feet_do_not_slide() {
    let m = model("own/fighter_blue").unwrap();
    let t = timing("garen");
    let run = name_hash("Run");
    let (long, pace) = (t.clip(run).unwrap(), t.pace(run).unwrap());
    let sole = |at: f32| {
        let who = Actor { now: Act { clips: vec![run], t: at, last: None, loops: true, under: None }, ..Default::default() };
        let s = m.skeleton.stand(&m.pose(&who).pose)[people::SHIN[0]];
        // 44 below the knee
        [s[3] - s[1] * 44., s[7] - s[5] * 44., s[11] - s[9] * 44.]
    };
    let (a, b) = (sole(long * 0.1), sole(long * 0.4));
    assert!((a[2] - b[2] - pace * long * 0.3).abs() < 6., "{a:?} {b:?} {pace}");
    assert!(a[1].abs() < 4. && b[1].abs() < 4., "{a:?} {b:?}");
}
#[test]
fn who_is_who() {
    assert_eq!(champion("Ashe", false), "own/marksman_blue");
    assert_eq!(champion("SomebodyNew", true), "own/fighter_red");
    assert_eq!(unit("sru_chaosminionsiege", None).as_deref(), Some("own/minion_siege_red"));
    assert_eq!(unit("monkeykingclone", Some(true)).as_deref(), Some("own/fighter_red"));
    assert_eq!(unit("sru_dragon_fire", None).as_deref(), Some("own/dragon_fire"));
    for nobody in ["", "testcubeRender", "sru_crabward", "kayn", "zoe", "sruap_mapprop"] {
        assert_eq!(unit(nobody, Some(false)), None, "{nobody}");
    }
    assert!(model("own/nobody").is_none() && model("champion/ashe_0").is_none());
    let mut seen: Vec<&str> = CHAMPIONS.iter().flat_map(|c| c.1.split_whitespace()).collect();
    let n = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), n, "somebody is in two classes");
}
