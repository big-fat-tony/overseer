//! Which key does what: as the player has it in the game, whose settings the app hands over, else A, S, D and F.
use std::collections::HashMap;

/// What a key is for, and what the game calls it in the section `GameEvents` of its `input.ini`. The app reads the same list, and nothing else.
/// (`evtShowCharacterMenu` shows a champion's numbers and their attack range while it is held.)
const NAMES: &str = include_str!("../contract/keys.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// "Attack Move Click": at once, at the cursor.
    Strike,
    /// "Attack Move": with the next left click.
    Aim,
    Stop,
    /// While it is held.
    Range,
    /// Either summoner spell.
    Flash,
}
use Deed::*;
const DEEDS: [(Deed, &str, &[u8]); 5] = [(Strike, "strike", b"A"), (Aim, "aim", b""), (Stop, "stop", b"S"), (Range, "range", b"A"), (Flash, "flash", b"DF")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// As Windows and the browsers count them (`keyCode`).
    Code(u32),
    /// Of the mouse, as the browsers count them: 0 is the left one, 1 the middle one, 2 the right one.
    Button(i16),
}
/// Shift, Ctrl, Alt.
pub type With = [bool; 3];
const WITH: [&str; 3] = ["Shift", "Ctrl", "Alt"];
const NAMED: [(&str, &str, u32); 10] = [
    ("space", "Space", 32),
    ("tab", "Tab", 9),
    ("return", "Enter", 13),
    ("backspace", "Backspace", 8),
    ("left arrow", "Left arrow", 37),
    ("up arrow", "Up arrow", 38),
    ("right arrow", "Right arrow", 39),
    ("down arrow", "Down arrow", 40),
    ("home", "Home", 36),
    ("end", "End", 35),
];
/// The game counts them from 1: left, right, middle.
const BUTTONS: [(&str, &str, i16); 5] =
    [("button 1", "left click", 0), ("button 2", "right click", 2), ("button 3", "middle click", 1), ("button 4", "mouse button 4", 3), ("button 5", "mouse button 5", 4)];

impl Key {
    fn parse(name: &str) -> Option<Key> {
        let name = name.trim().to_ascii_lowercase();
        if let [c @ (b'a'..=b'z' | b'0'..=b'9')] = name.as_bytes() {
            return Some(Key::Code(c.to_ascii_uppercase().into()));
        }
        if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
            return (1..=12).contains(&n).then_some(Key::Code(111 + n));
        }
        let button = || BUTTONS.iter().find(|b| b.0 == name).map(|b| Key::Button(b.2));
        NAMED.iter().find(|k| k.0 == name).map(|k| Key::Code(k.2)).or_else(button)
    }
    /// What the browser says of a key: `keyCode`, `code` and `key`. The first is the letter on the player's keyboard whatever Shift and Caps Lock do; it
    /// says nothing of worth (0, 229) while Windows writes with an input method, and then the place on the keyboard counts.
    pub fn of(key_code: u32, code: &str, key: &str) -> Key {
        if ![0, 229].contains(&key_code) {
            return Key::Code(key_code);
        }
        let place = code.strip_prefix("Key").or(code.strip_prefix("Digit")).unwrap_or(key);
        Key::parse(place).unwrap_or(Key::Code(0))
    }
    fn words(self) -> String {
        match self {
            Key::Button(b) => BUTTONS.iter().find(|x| x.2 == b).map_or(String::new(), |x| x.1.into()),
            Key::Code(c @ 112..=123) => format!("F{}", c - 111),
            Key::Code(c) => NAMED.iter().find(|x| x.2 == c).map_or_else(|| char::from_u32(c).into_iter().collect(), |x| x.1.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Chord {
    key: Key,
    with: With,
}
impl Chord {
    fn words(self) -> String {
        let with: String = WITH.iter().zip(self.with).filter(|w| w.1).map(|w| format!("{} + ", w.0)).collect();
        with + &self.key.words()
    }
}
/// `[Shift][Button 5],[<Unbound>]`. None: something in it is not known here.
fn chords(value: &str) -> Option<Vec<Chord>> {
    let mut all = vec![];
    for one in value.split("],").map(str::trim).filter(|v| !v.is_empty()) {
        let mut names: Vec<&str> = one.strip_prefix('[')?.trim_end_matches(']').split("][").collect();
        let last = names.pop()?;
        if last.eq_ignore_ascii_case("<unbound>") {
            continue;
        }
        let mut with = [false; 3];
        for n in names {
            with[WITH.iter().position(|w| w.eq_ignore_ascii_case(n))?] = true;
        }
        all.push(Chord { key: Key::parse(last)?, with });
    }
    Some(all)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keys(Vec<(Deed, Chord)>);
impl Default for Keys {
    fn default() -> Keys {
        Keys::read(&HashMap::new())
    }
}
impl Keys {
    /// What the app reads.
    pub fn names() -> impl Iterator<Item = &'static str> {
        NAMES.lines().filter_map(|l| Some(l.split_once(' ')?.1))
    }
    /// `game`: name and value, as in the game's settings. Who has taken a key away there has none here; what cannot be read is the usual one.
    pub fn read(game: &HashMap<String, String>) -> Keys {
        let mut all = vec![];
        for (deed, word, usual) in DEEDS {
            let values = NAMES.lines().filter_map(|l| l.strip_prefix(word)?.strip_prefix(' ')).map(|n| game.get(n).and_then(|v| chords(v)));
            let read: Vec<_> = values.collect();
            let known = read.iter().any(Option::is_some);
            let mut mine: Vec<Chord> = read.iter().flatten().flatten().copied().collect();
            if mine.is_empty() && (!known || read.iter().any(Option::is_none)) {
                mine = usual.iter().map(|c| Chord { key: Key::Code((*c).into()), with: [false; 3] }).collect();
            }
            all.extend(mine.into_iter().map(|c| (deed, c)));
        }
        // (attacking with a click that follows is bound, attacking at once could not be read: not both on one key)
        let aims: Vec<Chord> = all.iter().filter(|x| x.0 == Aim).map(|x| x.1).collect();
        if !game.contains_key("evtPlayerAttackMoveClick") {
            all.retain(|x| x.0 != Strike || !aims.contains(&x.1));
        }
        Keys(all)
    }
    /// All a key is for with these held. Of [a] and [Shift][a] the longer one counts; Shift too much is no harm, Ctrl and Alt are.
    pub fn deeds(&self, key: Key, with: With) -> Vec<Deed> {
        let fits = |c: &Chord| c.key == key && (0..3).all(|i| c.with[i] == with[i] || (i == 0 && with[0]));
        let long = |c: &Chord| c.with.iter().filter(|w| **w).count();
        let there: Vec<_> = self.0.iter().filter(|x| fits(&x.1)).collect();
        let longest = there.iter().map(|x| long(&x.1)).max().unwrap_or(0);
        there.iter().filter(|x| long(&x.1) == longest).map(|x| x.0).collect()
    }
    /// Lets the camera go and catches it again: Y as in the game, or the first of the next that the player has for nothing else.
    pub fn camera(&self) -> char {
        let free = |c: &char| !self.0.iter().any(|x| x.1.key == Key::Code(*c as u32) && x.1.with == [false; 3]);
        ['Y', 'U', 'I', 'O', 'L', 'K'].into_iter().find(free).unwrap_or('Y')
    }
    /// The keys of it, "D or F"; empty: it has none.
    pub fn of(&self, deed: Deed) -> String {
        let mut all: Vec<String> = vec![];
        for (_, c) in self.0.iter().filter(|x| x.0 == deed) {
            let w = c.words();
            if !all.contains(&w) {
                all.push(w);
            }
        }
        all.join(" or ")
    }
    /// What to press while last hitting.
    pub fn farming(&self) -> String {
        let [strike, aim, stop, range] = [Strike, Aim, Stop, Range].map(|d| self.of(d));
        let mut all = vec!["Right click walks and attacks.".to_string()];
        let shows = |k: &str| if k == range { " Held, it shows your range." } else { "" };
        if !strike.is_empty() {
            all.push(format!("{} attacks the enemy nearest to your cursor.{}", first(&strike), shows(&strike)));
        }
        if !aim.is_empty() {
            all.push(format!("{} and a left click {}.", first(&aim), if strike.is_empty() { "attack the enemy nearest to your cursor" } else { "do too" }));
        }
        if !range.is_empty() && range != strike {
            all.push(format!("{} shows your range while held.", first(&range)));
        }
        if !stop.is_empty() {
            all.push(format!("{} stops.", first(&stop)));
        }
        all.join(" ") + &format!(" {} frees the camera, Esc pauses.", self.camera())
    }
    /// And while dodging. `own`: in a round from a real game.
    pub fn dodging(&self, own: bool) -> String {
        let stop = match self.of(Stop) {
            s if s.is_empty() => s,
            s => format!(" {} stops.", first(&s)),
        };
        let flash = match self.of(Flash) {
            f if own || f.is_empty() => String::new(),
            f => format!(" {} is Flash.", first(&f)),
        };
        format!("Right click walks.{flash}{stop} {}Esc pauses.", if own { String::new() } else { format!("{} frees the camera, ", self.camera()) })
    }
}
/// With a capital letter, as a sentence begins.
fn first(words: &str) -> String {
    let mut c = words.chars();
    c.next().map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
}

/// What is held down.
#[derive(Default)]
pub struct Hands {
    down: Vec<(Key, Vec<Deed>)>,
    /// The next left click attacks.
    pub aims: bool,
}
impl Hands {
    /// A key goes down. What is to be done now: nothing while it is only held on. One that was held before the round began shows what it shows while held.
    pub fn press(&mut self, key: Key, deeds: Vec<Deed>, again: bool) -> Vec<Deed> {
        if again {
            if deeds.contains(&Range) && !self.down.iter().any(|d| d.0 == key) {
                self.down.push((key, vec![Range]));
            }
            return vec![];
        }
        self.release(key);
        self.down.push((key, deeds.clone()));
        deeds
    }
    /// Whatever Shift does meanwhile.
    pub fn release(&mut self, key: Key) {
        self.down.retain(|d| d.0 != key);
    }
    /// The window is not in front, or the round does not go on.
    pub fn let_go(&mut self) {
        *self = Hands::default();
    }
    pub fn shows_range(&self) -> bool {
        self.aims || self.down.iter().any(|d| d.1.contains(&Range))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Key = Key::Code(65);
    const NONE: With = [false; 3];
    const SHIFT: With = [true, false, false];
    fn keys(all: &[(&str, &str)]) -> Keys {
        Keys::read(&all.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect())
    }
    #[test]
    fn a_s_d_and_f_when_nothing_is_known() {
        let k = Keys::default();
        assert_eq!(k.deeds(A, NONE), [Strike, Range]);
        assert_eq!(b"SDFQ".map(|c| k.deeds(Key::Code(c.into()), NONE)), [vec![Stop], vec![Flash], vec![Flash], vec![]]);
        assert_eq!(keys(&[("evtPlayerAttackMoveClick", "[Hyper][a]"), ("evtShowCharacterMenu", "nonsense")]), k);
    }
    #[test]
    fn one_key_for_two_things() {
        let k = keys(&[("evtPlayerAttackMoveClick", "[a]"), ("evtShowCharacterMenu", "[a]"), ("evtPlayerAttackMove", "[<Unbound>],[<Unbound>]")]);
        assert_eq!(k.deeds(A, NONE), [Strike, Range]);
        assert_eq!(k.deeds(A, SHIFT), [Strike, Range], "Shift is no harm");
        assert!(k.deeds(A, [false, true, false]).is_empty() && k.deeds(A, [false, false, true]).is_empty());
    }
    #[test]
    fn several_keys_modifiers_and_the_mouse() {
        let k = keys(&[("evtPlayerAttackMoveClick", "[Shift][Button 2],[x]"), ("evtPlayerAttackMove", "[a]"), ("evtPlayerStopPosition", "[Shift][x],")]);
        assert_eq!((k.deeds(Key::Button(2), SHIFT), k.deeds(Key::Button(2), NONE)), (vec![Strike], vec![]));
        assert_eq!((k.deeds(Key::Code(88), NONE), k.deeds(Key::Code(88), SHIFT)), (vec![Strike], vec![Stop]), "the longer one");
        assert_eq!(k.deeds(A, NONE), [Aim, Range]);
        assert_eq!((k.of(Strike), k.of(Stop)), ("Shift + right click or X".into(), "Shift + X".into()));
    }
    #[test]
    fn a_key_that_was_taken_away() {
        let none = "[<Unbound>]";
        let k = keys(&[("evtPlayerAttackMoveClick", none), ("evtPlayerStopPosition", none), ("evtPlayerHoldPosition", "[h],"), ("evtShowCharacterMenu", "")]);
        assert!(k.deeds(A, NONE).is_empty() && k.deeds(Key::Code(83), NONE).is_empty());
        assert_eq!(k.deeds(Key::Code(72), NONE), [Stop]);
        assert_eq!(k.farming(), "Right click walks and attacks. H stops. Y frees the camera, Esc pauses.");
        // half of it is not known: S stays
        assert_eq!(keys(&[("evtPlayerStopPosition", none)]).deeds(Key::Code(83), NONE), [Stop]);
    }
    #[test]
    fn attacking_with_a_click_that_follows() {
        let k = keys(&[("evtPlayerAttackMove", "[a]")]);
        assert_eq!(k.deeds(A, NONE), [Aim, Range]);
        assert!(k.farming().contains("A and a left click attack the enemy nearest to your cursor."), "{}", k.farming());
        let both = keys(&[("evtPlayerAttackMove", "[x]"), ("evtPlayerAttackMoveClick", "[a]"), ("evtShowCharacterMenu", "[c]")]);
        assert_eq!(both.farming(), "Right click walks and attacks. A attacks the enemy nearest to your cursor. X and a left click do too. C shows your range while held. S stops. Y frees the camera, Esc pauses.");
    }
    #[test]
    fn keys_as_the_game_names_them() {
        let of = |n: &str| Key::parse(n);
        assert_eq!([of("F1"), of("F12"), of("F13"), of("5"), of("Space"), of("Down Arrow")], [Some(112), Some(123), None, Some(53), Some(32), Some(40)].map(|c| c.map(Key::Code)));
        assert_eq!(["Button 1", "Button 2", "Button 3", "Button 5"].map(of), [0, 2, 1, 4].map(|b| Some(Key::Button(b))));
        assert_eq!([Key::Code(112), Key::Code(32), Key::Code(53), Key::Button(3)].map(Key::words), ["F1", "Space", "5", "mouse button 4"]);
    }
    #[test]
    fn a_letter_whatever_the_browser_says_of_it() {
        assert_eq!([Key::of(65, "KeyA", "a"), Key::of(65, "KeyA", "A"), Key::of(65, "KeyQ", "a")], [A; 3], "Caps Lock, Shift, a French keyboard");
        assert_eq!([Key::of(229, "KeyA", "Process"), Key::of(0, "", "a")], [A; 2], "an input method, a key somebody sends");
        assert_eq!((Key::of(49, "Digit1", "!"), Key::of(0, "", "Dead")), (Key::Code(49), Key::Code(0)));
    }
    #[test]
    fn the_words_say_the_players_own_keys() {
        let k = Keys::default();
        assert_eq!(k.farming(), "Right click walks and attacks. A attacks the enemy nearest to your cursor. Held, it shows your range. S stops. Y frees the camera, Esc pauses.");
        assert_eq!((k.dodging(false), k.dodging(true)), ("Right click walks. D or F is Flash. S stops. Y frees the camera, Esc pauses.".into(), "Right click walks. S stops. Esc pauses.".into()));
        assert_eq!(k.of(Flash), "D or F");
        assert_eq!(keys(&[("evtCastAvatarSpell1", "[d]"), ("evtSmartCastAvatarSpell1", "[d]")]).of(Flash), "D", "said once");
    }
    #[test]
    fn the_camera_has_a_key_of_its_own() {
        let k = keys(&[("evtPlayerStopPosition", "[y]")]);
        assert_eq!((Keys::default().camera(), k.camera()), ('Y', 'U'));
        assert!(k.farming().ends_with("Y stops. U frees the camera, Esc pauses."), "{}", k.farming());
        assert_eq!(keys(&[("evtPlayerStopPosition", "[Shift][y]")]).camera(), 'Y');
    }
    #[test]
    fn a_held_key_does_its_deed_once() {
        let mut h = Hands::default();
        let k = Keys::default();
        assert_eq!(h.press(A, k.deeds(A, NONE), false), [Strike, Range]);
        assert!((0..30).all(|_| h.press(A, k.deeds(A, NONE), true).is_empty()) && h.shows_range());
        h.release(Key::Code(83));
        assert!(h.shows_range(), "another key");
        h.release(A);
        assert!(!h.shows_range());
        assert_eq!(h.press(A, k.deeds(A, NONE), false).len(), 2);
    }
    #[test]
    fn nothing_stays_when_the_window_loses_the_keyboard() {
        let mut h = Hands::default();
        h.press(A, vec![Strike, Range], false);
        h.aims = true;
        h.let_go();
        assert!(!h.shows_range() && !h.aims);
        // it is still down when the round goes on: that is no new press, but it is held
        assert!(h.press(A, vec![Strike, Range], true).is_empty() && h.shows_range());
        h.release(A);
        assert!(!h.shows_range() && h.press(A, vec![Strike], true).is_empty() && !h.shows_range());
        // its release was never told: the next press counts all the same
        h.press(A, vec![Strike], false);
        assert_eq!(h.press(A, vec![Strike], false), [Strike]);
    }
    #[test]
    fn each_line_of_the_list_is_for_something() {
        assert!(NAMES.lines().all(|l| l.split_once(' ').is_some_and(|(w, n)| DEEDS.iter().any(|d| d.1 == w) && n.starts_with("evt"))));
        assert!(DEEDS.iter().all(|d| NAMES.lines().any(|l| l.starts_with(d.1))));
        assert_eq!(Keys::names().count(), 9);
    }
}
