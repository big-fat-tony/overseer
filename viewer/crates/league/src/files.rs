//! What the pack gets, made from the game's files. `file` reads one: the archive below the game's `DATA/FINAL`, and the path in it.
use std::collections::HashSet;

use crate::bank::{self, Events, Part};
use crate::cursor::Picture;
use crate::sounds::{pack, Kind, Wave};

pub type File<'a> = &'a dyn Fn(&str, &str) -> Option<Vec<u8>>;

/// The pointer over the ground.
const CURSOR: (&str, &str) = ("UI.wad.client", "assets/ux/cursors/upscaled/hover_precise.tga");
const FLASH: (&str, &str) = ("Maps/Shipping/Common.wad.client", "assets/sounds/wwise2016/sfx/shared/misc_gameplay_sfx");
/// So many of a kind are enough.
const TAKES: usize = 3;

/// How the events of a spell are called, for each kind; of each list the first there is counts. (What leaves and what flies are two that sound at once.)
const EVENTS: [(Kind, &[&str]); 5] = [
    (Kind::Cast, &["OnCast", "cast", "buffactivate"]),
    (Kind::Flight, &["OnMissileLaunch", "missilelaunch", "misslelaunch", "fall"]),
    (Kind::Flight, &["OnMissileCast", "missilecast"]),
    (Kind::Land, &["explode", "explosion", "explo", "buffdeactivate"]),
    (Kind::Hit, &["champ_hit", "hit_champ", "OnHit", "hit", "hitdirect", "hitsingle"]),
];
/// What a spell's name can have at its end where it is about a part of it.
const PARTS: [&str; 7] = ["", "missile", "mis", "mistrue", "dummy", "spell", "sounddummy"];

pub fn cursor(file: File) -> Option<Vec<u8>> {
    Some(Picture::of_tga(&file(CURSOR.0, CURSOR.1)?)?.pack())
}

/// The sounds of a champion's skill shot in the usual skin. `champion`: Data Dragon's id.
pub fn sounds(file: File, champion: &str, spell: &str, missile: &str) -> Option<Vec<u8>> {
    let path = format!("assets/sounds/wwise2016/sfx/characters/{0}/skins/base/{0}_base_sfx", champion.to_lowercase());
    of_banks(file, (&format!("Champions/{champion}.wad.client"), &path), &|e| of_spell(e, champion, spell, missile))
}
/// That of the summoner spell, as a cast.
pub fn flash(file: File) -> Option<Vec<u8>> {
    of_banks(file, FLASH, &|_| vec![(Kind::Cast, "Play_sfx_SummonerFlash_OnCast".into())])
}
fn of_banks(file: File, (archive, path): (&str, &str), named: &dyn Fn(&Events) -> Vec<(Kind, String)>) -> Option<Vec<u8>> {
    let [events, audio] = ["events", "audio"].map(|x| file(archive, &format!("{path}_{x}.bnk")));
    let (events, audio) = (events?, audio?);
    let events = Events::read(&events);
    let wave = |p: &Part| Some(Wave::read(bank::audio(&audio, p.audio)?)?.as_played(p.gain, p.delay));
    Some(pack(&mixed(&events, &named(&events), &wave)))
}
/// The events of a spell that this bank has. (The skin's own list of names is not complete, so they are guessed.)
fn of_spell(events: &Events, champion: &str, spell: &str, missile: &str) -> Vec<(Kind, String)> {
    let root = ["missile", "mis"].iter().find_map(|x| spell.strip_suffix(x)).unwrap_or(spell);
    let whats: Vec<String> = [spell, missile].iter().map(|s| s.to_string()).chain(PARTS.iter().map(|p| format!("{root}{p}"))).collect();
    let first = |ends: &[&str]| {
        let all = ends.iter().flat_map(|e| whats.iter().map(move |w| format!("Play_sfx_{champion}_{w}_{e}")));
        all.into_iter().find(|n| !events.plays(n, 0).is_empty())
    };
    EVENTS.iter().filter_map(|(kind, ends)| Some((*kind, first(ends)?))).collect()
}
/// All events of a kind sound at once.
fn mixed(events: &Events, named: &[(Kind, String)], wave: &dyn Fn(&Part) -> Option<Wave>) -> Vec<(Kind, Wave)> {
    let of = |kind: Kind, take: usize| named.iter().filter(|e| e.0 == kind).flat_map(|e| events.plays(&e.1, take)).collect::<Vec<Part>>();
    let mut done = HashSet::new();
    let mut all = vec![];
    for kind in Kind::ALL {
        for v in (0..TAKES).map(|take| of(kind, take)) {
            if done.insert((kind, v.iter().map(|p| p.audio).collect::<Vec<_>>())) {
                all.extend(v.iter().filter_map(wave).reduce(|a, b| a.with(&b)).map(|w| (kind, w)));
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cursor::tests::tga;
    #[test]
    fn a_spell_has_its_events() {
        let b = bank::tests::events();
        let e = Events::read(&b);
        let should = [(Kind::Cast, "Play_sfx_Zap_zapq_OnCast".to_string()), (Kind::Hit, "Play_sfx_Zap_zapq_OnHit".into())];
        assert_eq!(of_spell(&e, "Zap", "zapq", "zapq"), should);
        assert_eq!(of_spell(&e, "Zap", "zapqmissile", "other"), should, "without what is only a part");
        assert_eq!(of_spell(&e, "Zap", "zapw", "zapw"), []);
    }
    #[test]
    fn what_sounds_at_once_is_one_sound() {
        let b = bank::tests::events();
        let named = [(Kind::Cast, "Play_sfx_Zap_ZapQ_OnCast".into()), (Kind::Hit, "Play_sfx_Zap_ZapQ_OnHit".into())];
        // (73 cannot be read)
        let wave = |p: &Part| (p.audio != 73).then(|| Wave { rate: 100, samples: vec![(p.audio - 70) as f32; 2] });
        let v = mixed(&Events::read(&b), &named, &wave);
        let should = [(Kind::Cast, 3.), (Kind::Cast, 1.), (Kind::Hit, 1.)];
        assert_eq!(v, should.map(|(k, s)| (k, Wave { rate: 100, samples: vec![s; 2] })));
    }
    #[test]
    fn the_cursor_comes_whole() {
        let file = |wad: &str, path: &str| (wad == "UI.wad.client" && path.ends_with(".tga")).then(|| tga(2, 128, 128, true, &[7; 4 * 128 * 128]));
        let p = Picture::unpack(&cursor(&file).unwrap()).unwrap();
        assert_eq!((p.wide, p.high), (128, 128));
        assert_eq!(cursor(&|_, _| None), None);
    }
    #[test]
    fn sounds_come_from_the_banks_of_the_champion() {
        let file = |wad: &str, path: &str| {
            let own = wad == "Champions/Zap.wad.client" && path.starts_with("assets/sounds/wwise2016/sfx/characters/zap/skins/base/zap_base_sfx_");
            own.then(|| if path.ends_with("_events.bnk") { bank::tests::events() } else { vec![] })
        };
        assert_eq!(sounds(&file, "Zap", "zapq", "zapq"), Some(vec![]), "no audio in them");
        assert_eq!((sounds(&file, "Zip", "zapq", "zapq"), flash(&file)), (None, None));
    }
}
