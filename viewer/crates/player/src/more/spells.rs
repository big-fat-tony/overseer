//! The enemies' key spells: those that hold somebody. Which: the replay watcher's list, from what held champions in decoded games.
use crate::Replay;
use ovr_format::*;

/// Champion (Data Dragon's id in small letters) and its slots, the one that matters most first.
const KEYS: &[(&str, &str)] = &[
    ("ahri", "E"),
    ("alistar", "QW"),
    ("ambessa", "R"),
    ("amumu", "QR"),
    ("anivia", "QW"),
    ("annie", "R"),
    ("ashe", "R"),
    ("aurelionsol", "R"),
    ("azir", "R"),
    ("bard", "QR"),
    ("belveth", "W"),
    ("blitzcrank", "QE"),
    ("brand", "Q"),
    ("braum", "R"),
    ("briar", "QE"),
    ("camille", "E"),
    ("cassiopeia", "R"),
    ("chogath", "Q"),
    ("darius", "E"),
    ("diana", "R"),
    ("draven", "E"),
    ("elise", "E"),
    ("fiddlesticks", "QR"),
    ("galio", "EW"),
    ("gnar", "RW"),
    ("gragas", "ER"),
    ("hecarim", "ER"),
    ("heimerdinger", "E"),
    ("hwei", "E"),
    ("irelia", "E"),
    ("ivern", "Q"),
    ("janna", "QR"),
    ("jarvaniv", "R"),
    ("jax", "E"),
    ("jayce", "E"),
    ("jhin", "W"),
    ("jinx", "E"),
    ("ksante", "RW"),
    ("kalista", "R"),
    ("kennen", "RW"),
    ("kled", "R"),
    ("leesin", "R"),
    ("leona", "EQR"),
    ("lissandra", "WR"),
    ("lulu", "WR"),
    ("lux", "Q"),
    ("malphite", "R"),
    ("maokai", "QWR"),
    ("mel", "E"),
    ("milio", "Q"),
    ("monkeyking", "R"),
    ("mordekaiser", "E"),
    ("morgana", "Q"),
    ("nami", "QR"),
    ("nautilus", "QR"),
    ("neeko", "ER"),
    ("nilah", "R"),
    ("nocturne", "W"),
    ("nunu", "WR"),
    ("orianna", "R"),
    ("ornn", "REW"),
    ("pantheon", "W"),
    ("poppy", "EWR"),
    ("pyke", "QE"),
    ("qiyana", "R"),
    ("quinn", "E"),
    ("rakan", "WR"),
    ("rammus", "EQR"),
    ("rell", "QWR"),
    ("renata", "Q"),
    ("renekton", "W"),
    ("riven", "W"),
    ("ryze", "W"),
    ("sejuani", "QR"),
    ("senna", "W"),
    ("seraphine", "ER"),
    ("sett", "ER"),
    ("shen", "E"),
    ("shyvana", "R"),
    ("singed", "E"),
    ("sion", "QR"),
    ("sona", "R"),
    ("swain", "E"),
    ("sylas", "E"),
    ("syndra", "E"),
    ("tahmkench", "W"),
    ("taliyah", "W"),
    ("taric", "E"),
    ("thresh", "QE"),
    ("tristana", "R"),
    ("trundle", "E"),
    ("urgot", "E"),
    ("varus", "R"),
    ("vayne", "E"),
    ("veigar", "E"),
    ("velkoz", "E"),
    ("vex", "W"),
    ("vi", "R"),
    ("viego", "W"),
    ("viktor", "W"),
    ("volibear", "QR"),
    ("warwick", "E"),
    ("xayah", "E"),
    ("xerath", "E"),
    ("xinzhao", "QR"),
    ("yasuo", "R"),
    ("yone", "R"),
    ("yorick", "W"),
    ("zaahen", "W"),
    ("zac", "QER"),
    ("ziggs", "W"),
    ("zilean", "Q"),
    ("zyra", "E"),
];
/// From this level on everybody has their three abilities.
const ALL_THREE: i32 = 3;
const ULTIMATE: i32 = 6;
/// A cast shows a moment after it begins.
const NOTICED: Ms = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub slot: u8,
    /// Milliseconds until it is ready again; 0: up, as far as anybody saw.
    pub left: Ms,
}

/// Is this a key spell: one that holds somebody? `champion` in small letters.
pub fn holds(champion: &str, slot: u8) -> bool {
    let key = |k: u8| b"QWER".get(usize::from(slot)) == Some(&k);
    KEYS.iter().any(|k| k.0 == champion && k.1.bytes().any(key))
}

impl Replay {
    /// The key spells of an enemy as their opponents know them: a cast nobody saw does not count.
    pub fn keys(&self, h: u8, t: Ms) -> Vec<Key> {
        let Some(who) = self.meta().and_then(|m| m.players.get(h as usize)) else { return vec![] };
        let name = who.champion.to_lowercase();
        let Some(slots) = KEYS.iter().find(|k| k.0 == name).map(|k| k.1) else { return vec![] };
        let slots = slots.bytes().filter_map(|k| b"QWER".iter().position(|x| *x == k)).map(|s| s as u8);
        slots.filter_map(|slot| Some(Key { slot, left: self.key_left(h, slot, t)? })).collect()
    }
    /// Milliseconds until a spell of an enemy is ready, as their opponents know it; None: they can't know that it is learned.
    pub(crate) fn key_left(&self, h: u8, slot: u8, t: Ms) -> Option<Ms> {
        let seen = self.cast_seen(h, slot, t);
        let level = self.level_since(h, t).map_or(0, |l| l.1);
        (seen.is_some() || level >= if slot == 3 { ULTIMATE } else { ALL_THREE }).then(|| seen.map_or(0, |at| at.saturating_sub(t)))
    }
    /// When the spell is ready again after the last cast the other team saw.
    pub(crate) fn cast_seen(&self, h: u8, slot: u8, t: Ms) -> Option<Ms> {
        let v = &self.tables()?.players.get(h as usize)?.cooldowns;
        let v = &v[..v.partition_point(|c| c.0 <= t)];
        v.iter().rev().filter(|c| c.1 == slot).find(|c| self.in_sight(h, c.0) || self.in_sight(h, (c.0 + NOTICED).min(t))).map(|c| c.2)
    }
    /// Whether the other team saw what a champion cast at `t`.
    pub(crate) fn noticed(&self, h: u8, t: Ms) -> bool {
        self.in_sight(h, t) || self.in_sight(h, t + NOTICED)
    }
}
