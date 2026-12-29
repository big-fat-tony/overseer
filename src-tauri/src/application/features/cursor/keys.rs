//! The keys that move the game's camera: read once from the game's own settings, then asked for one
//! by one while the game is in front. No other key is ever asked for, and what is saved is only
//! what the key does, not which one it is.

use std::path::Path;

use super::format::{Action, ACTIONS};
use super::settings::{in_cfg, in_persisted, text};

/// What the game calls it, in the section `GameEvents`.
fn name(a: Action) -> &'static str {
    match a {
        Action::Centre => "evtCameraSnap",
        Action::SelectSelf => "evtSelectSelf",
        Action::Ally1 => "evtSelectAlly1",
        Action::Ally2 => "evtSelectAlly2",
        Action::Ally3 => "evtSelectAlly3",
        Action::Ally4 => "evtSelectAlly4",
        Action::Lock => "evtCameraLockToggle",
    }
}

/// As Windows counts keys.
type Key = u8;
const MODIFIERS: [(&str, Key); 3] = [("shift", 0x10), ("ctrl", 0x11), ("alt", 0x12)];

#[derive(Clone, Debug, PartialEq)]
struct Binding {
    action: Action,
    key: Key,
    with: Vec<Key>,
}

/// What a key that is down does. `None`: nothing of ours, or it was already down when the game
/// came to the front.
type Press = Option<Action>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keys {
    bindings: Vec<Binding>,
    /// Those that could be read, also one that has no key.
    pub known: Vec<Action>,
    down: Vec<(Key, Press)>,
}

/// `config`: League's folder `Config`.
pub fn read(config: &Path) -> Keys {
    find(
        &text(&config.join("input.ini")),
        &text(&config.join("PersistedSettings.json")),
    )
}

fn find(ini: &str, persisted: &str) -> Keys {
    let persisted = serde_json::from_str(persisted).unwrap_or_default();
    let mut all = Keys::default();
    for action in ACTIONS {
        let value = in_cfg(ini, "GameEvents", name(action))
            .or_else(|| in_persisted(&persisted, "Input.ini", "GameEvents", name(action)));
        if let Some(b) = value.and_then(|v| bindings(action, v)) {
            all.bindings.extend(b);
            all.known.push(action);
        }
    }
    all
}

/// `[Shift][Button 5],[<Unbound>]`. `None`: something in it is not known here.
fn bindings(action: Action, value: &str) -> Option<Vec<Binding>> {
    let mut all = Vec::new();
    for one in value.split("],").map(str::trim).filter(|v| !v.is_empty()) {
        let mut names: Vec<_> = one
            .strip_prefix('[')?
            .trim_end_matches(']')
            .split("][")
            .collect();
        let last = names.pop()?;
        if last.eq_ignore_ascii_case("<unbound>") {
            continue;
        }
        let modifier = |n: &str| MODIFIERS.iter().find(|m| m.0.eq_ignore_ascii_case(n));
        let with = names
            .iter()
            .map(|n| Some(modifier(n)?.1))
            .collect::<Option<_>>()?;
        all.push(Binding {
            action,
            key: key(last)?,
            with,
        });
    }
    Some(all)
}

fn key(name: &str) -> Option<Key> {
    let name = name.to_ascii_lowercase();
    if let [c @ (b'a'..=b'z' | b'0'..=b'9')] = name.as_bytes() {
        return Some(c.to_ascii_uppercase());
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse().ok()) {
        return (1..=12u8).contains(&n).then(|| 0x6f + n);
    }
    Some(match name.as_str() {
        "space" => 0x20,
        "tab" => 0x09,
        "button 3" => 0x04,
        "button 4" => 0x05,
        "button 5" => 0x06,
        "left arrow" => 0x25,
        "up arrow" => 0x26,
        "right arrow" => 0x27,
        "down arrow" => 0x28,
        _ => return None,
    })
}

impl Keys {
    /// What is held now. `is_down` is only asked about the keys in the bindings.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub fn held(&mut self, is_down: impl Fn(Key) -> bool) -> Vec<Action> {
        let mut keys: Vec<Key> = self.bindings.iter().map(|b| b.key).collect();
        keys.sort_unstable();
        keys.dedup();
        self.down = keys
            .into_iter()
            .filter(|k| is_down(*k))
            .map(|k| {
                // it stays what it was when it went down, whatever Shift does meanwhile
                let was = self.down.iter().find(|d| d.0 == k);
                (k, was.map_or_else(|| self.press(k, &is_down), |d| d.1))
            })
            .collect();
        self.down.iter().filter_map(|d| d.1).collect()
    }

    /// Of [Button 5] and [Shift][Button 5] the longer one that fits.
    fn press(&self, key: Key, is_down: impl Fn(Key) -> bool) -> Press {
        let fits = |b: &&Binding| b.key == key && b.with.iter().all(|k| is_down(*k));
        let best = self
            .bindings
            .iter()
            .filter(fits)
            .max_by_key(|b| b.with.len());
        best.map(|b| b.action)
    }

    /// The game is not in front: nothing is asked, and what is down when it comes back was not
    /// pressed for it.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub fn away(&mut self) {
        self.down = self.bindings.iter().map(|b| (b.key, None)).collect();
    }

    /// For the Recorder's page.
    pub fn trouble(&self) -> Option<String> {
        let missing = ACTIONS.len() - self.known.len();
        (missing > 0).then(|| {
            if self.known.is_empty() {
                "none of your camera keys could be read from League's settings".into()
            } else {
                format!(
                    "{missing} of your {} camera keys could not be read from League's settings",
                    ACTIONS.len()
                )
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const INI: &str = "[GameEvents]\r\nevtCameraSnap=[Space]\r\nevtSelectAlly1=[Shift][Button 5],\r\nevtSelectAlly2=[Button 5]\r\nevtSelectAlly3=[z],[F4]\r\nevtSelectSelf=[F1]\r\nevtCastSpell1=[q]\r\n[Other]\r\nevtSelectAlly4=[x]\r\n";
    const PERSISTED: &str = r#"{"files":[{"name":"Input.ini","sections":[{"name":"GameEvents","settings":[
        {"name":"evtCameraSnap","value":"[y]"},{"name":"evtCameraLockToggle","value":"[<Unbound>]"},{"name":"evtSelectAlly4","value":"[Ctrl][Hyper]"}]}]}]}"#;
    const SHIFT: Key = 0x10;
    const BUTTON5: Key = 0x06;

    #[test]
    fn the_games_own_keys_and_nothing_guessed() {
        let all = find(INI, PERSISTED);
        use Action::*;
        // Ally4 has a key that is not known here
        assert_eq!(all.known, [Centre, SelectSelf, Ally1, Ally2, Ally3, Lock]);
        let keys: Vec<_> = all.bindings.iter().map(|b| (b.action, b.key)).collect();
        assert_eq!(
            keys,
            [
                (Centre, 0x20),
                (SelectSelf, 0x70),
                (Ally1, 6),
                (Ally2, 6),
                (Ally3, b'Z'),
                (Ally3, 0x73)
            ]
        );
        assert!(all.trouble().unwrap().starts_with("1 of your 7"));
        for other in ["", "{}", "[GameEvents]\nevtCameraSnap=Space"] {
            let none = find(other, other);
            assert!(none.known.is_empty() && none.bindings.is_empty());
            assert!(none.trouble().unwrap().starts_with("none"));
        }
    }

    /// The promise of the switch: with every key of the keyboard down, only the camera's are
    /// asked for, and Shift where one of them needs it.
    #[test]
    fn no_other_key_is_ever_asked_for() {
        let asked = RefCell::new(Vec::new());
        let mut keys = find(INI, PERSISTED);
        keys.held(|k| {
            asked.borrow_mut().push(k);
            true
        });
        let mut asked = asked.into_inner();
        asked.sort_unstable();
        asked.dedup();
        assert_eq!(asked, [BUTTON5, SHIFT, 0x20, b'Z', 0x70, 0x73]);
        assert!(Keys::default()
            .held(|_| panic!("no keys, no question"))
            .is_empty());
    }

    #[test]
    fn shift_counts_when_the_key_goes_down() {
        let mut keys = find(INI, PERSISTED);
        let mut held = |down: &[Key]| keys.held(|k| down.contains(&k));
        assert_eq!(held(&[SHIFT]), []);
        assert_eq!(held(&[SHIFT, BUTTON5]), [Action::Ally1]);
        assert_eq!(held(&[BUTTON5]), [Action::Ally1]);
        assert_eq!(held(&[]), []);
        assert_eq!(held(&[BUTTON5]), [Action::Ally2]);
        assert_eq!(held(&[BUTTON5, SHIFT]), [Action::Ally2]);
    }

    #[test]
    fn a_key_pressed_in_another_window_does_not_count() {
        let mut keys = find(INI, PERSISTED);
        keys.away();
        assert_eq!(keys.held(|k| k == 0x20), []);
        assert_eq!(keys.held(|_| false), []);
        assert_eq!(keys.held(|k| k == 0x20), [Action::Centre]);
    }
}
