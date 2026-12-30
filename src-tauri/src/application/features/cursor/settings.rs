//! The few of the game's own settings that say where the minimap and the HUD stood on the screen, and
//! how the camera was set.
//! Read once when a recording begins, from League's settings files, which are only opened for
//! reading. Everything else in them (chat, keys, sound) is passed over. A missing or unknown file
//! or value is no trouble: it is left out.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::format::Setting;
use serde_json::Value;

/// Where each stands in the game's files: section and name.
const WANTED: [(Setting, &str, &str); 10] = [
    (Setting::MinimapScale, "HUD", "MinimapScale"),
    (Setting::MinimapFlipped, "HUD", "FlipMiniMap"),
    (Setting::HudScale, "HUD", "GlobalScale"),
    (Setting::Width, "General", "Width"),
    (Setting::Height, "General", "Height"),
    (Setting::WindowMode, "General", "WindowMode"),
    (Setting::CameraLockMode, "HUD", "CameraLockMode"),
    (Setting::CameraMode, "General", "CameraMode"),
    (
        Setting::DynamicCameraLockMode,
        "HUD",
        "DynamicCameraLockMode",
    ),
    (Setting::ScrollSpeed, "HUD", "MapScrollSpeed"),
];
/// They are far smaller; anything larger is something else.
const LARGEST: u64 = 4 << 20;

/// `config`: League's folder `Config`.
pub fn read(config: &Path) -> Vec<(Setting, i32)> {
    // what this computer's game uses, then what League keeps for the account
    find(
        &text(&config.join("game.cfg")),
        &text(&config.join("PersistedSettings.json")),
    )
}

/// What the dodge trainer takes over, and nothing else.
#[derive(Debug, Default, PartialEq)]
pub struct ForTrainer {
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub window_mode: Option<i32>,
    /// How loud the effects are, 0 to 1.
    pub volume: Option<f64>,
    pub cursor_scale: Option<f64>,
}

/// `config`: League's folder `Config`.
pub fn for_trainer(config: &Path) -> ForTrainer {
    find_for_trainer(
        &text(&config.join("game.cfg")),
        &text(&config.join("PersistedSettings.json")),
    )
}

fn find_for_trainer(cfg: &str, persisted: &str) -> ForTrainer {
    let persisted = serde_json::from_str(persisted).unwrap_or_default();
    let of = |section, name| {
        in_cfg(cfg, section, name)
            .and_then(number)
            .or_else(|| in_persisted(&persisted, "Game.cfg", section, name).and_then(number))
    };
    let whole = |name| of("General", name).map(|v| v / 10_000);
    let part = |section, name| of(section, name).map(|v| f64::from(v) / 10_000.);
    let loud = |name| part("Volume", name).filter(|v| *v <= 1.);
    let muted = ["MasterMute", "SfxMute"].map(|name| of("Volume", name));
    let volume = loud("MasterVolume").zip(loud("SfxVolume"));
    ForTrainer {
        width: whole("Width"),
        height: whole("Height"),
        window_mode: whole("WindowMode"),
        volume: if muted.contains(&Some(10_000)) {
            Some(0.)
        } else {
            volume.map(|(all, effects)| all * effects)
        },
        cursor_scale: part("General", "CursorScale"),
    }
}

/// What the trainer has a key for; it reads the same list.
const KEYS: &str = include_str!("../../../../../viewer/crates/train/contract/keys.txt");

/// The keys of those few, as the game writes them; which key does anything else is not read.
/// `config`: League's folder `Config`.
pub fn keys_for_trainer(config: &Path) -> BTreeMap<String, String> {
    find_keys(
        &text(&config.join("input.ini")),
        &text(&config.join("PersistedSettings.json")),
    )
}

fn find_keys(ini: &str, persisted: &str) -> BTreeMap<String, String> {
    let persisted = serde_json::from_str(persisted).unwrap_or_default();
    let names = KEYS.lines().filter_map(|l| Some(l.split_once(' ')?.1));
    names
        .filter_map(|name| {
            let value = in_cfg(ini, "GameEvents", name)
                .or_else(|| in_persisted(&persisted, "Input.ini", "GameEvents", name))?;
            Some((name.to_string(), value.trim().to_string()))
        })
        .collect()
}

pub(super) fn text(file: &Path) -> String {
    let mut bytes = Vec::new();
    // (Windows lets others read, write and replace it meanwhile: `File::open` shares it all)
    let read = File::open(file).and_then(|f| f.take(LARGEST).read_to_end(&mut bytes));
    match read {
        Ok(_) => String::from_utf8_lossy(&bytes)
            .trim_start_matches('\u{feff}')
            .into(),
        Err(_) => String::new(),
    }
}

fn find(cfg: &str, persisted: &str) -> Vec<(Setting, i32)> {
    let persisted = serde_json::from_str(persisted).unwrap_or_default();
    WANTED
        .iter()
        .filter_map(|(what, section, name)| {
            let v = in_cfg(cfg, section, name)
                .and_then(number)
                .or_else(|| in_persisted(&persisted, "Game.cfg", section, name).and_then(number))?;
            Some((*what, v))
        })
        .collect()
}

/// In ten-thousandths, as the game writes them.
fn number(v: &str) -> Option<i32> {
    let v: f64 = v.trim().parse().ok()?;
    (0. ..100_000.)
        .contains(&v)
        .then(|| (v * 10_000.).round() as i32)
}

/// `[Section]`, then `Name=value` lines.
pub(super) fn in_cfg<'a>(cfg: &'a str, section: &str, name: &str) -> Option<&'a str> {
    let head = |l: &str| {
        l.trim()
            .strip_prefix('[')
            .and_then(|l| l.strip_suffix(']'))
            .map(|l| l.eq_ignore_ascii_case(section))
    };
    cfg.lines()
        .skip_while(|l| head(l) != Some(true))
        .skip(1)
        .take_while(|l| head(l).is_none())
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v)
}

/// The same as lists of `{name, ...}`: files, their sections, their settings.
pub(super) fn in_persisted<'a>(
    all: &'a Value,
    file: &str,
    section: &str,
    name: &str,
) -> Option<&'a str> {
    let named = |list: &'a Value, name: &str| {
        list.as_array()?.iter().find(|x| {
            x["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
    };
    let file = named(&all["files"], file)?;
    let section = named(&file["sections"], section)?;
    named(&section["settings"], name)?["value"].as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "[Chat]\r\nWidth=5\r\n[General]\r\nWidth=2560\r\nHeight=1440\r\nWindowMode=2\r\nCameraMode=1\r\nSomething=secret\r\n\r\n[HUD]\r\nMinimapScale=1.5000\r\nFlipMiniMap=x\r\n";
    const PERSISTED: &str = r#"{"description":"","files":[
        {"name":"Input.ini","sections":[{"name":"HUD","settings":[{"name":"GlobalScale","value":"9"}]}]},
        {"name":"Game.cfg","sections":[
            {"name":"Chat","settings":[{"name":"Name","value":"12"}]},
            {"name":"HUD","settings":[{"name":"MinimapScale","value":"3.0000"},{"name":"FlipMiniMap","value":"1"},{"name":"GlobalScale","value":"0.3300"},{"name":"CameraLockMode","value":"0"},{"name":"DynamicCameraLockMode","value":"2"},{"name":"MapScrollSpeed","value":"0.5000"},{"name":"KeyboardScrollSpeed","value":"0.7000"}]}]}]}"#;

    #[test]
    fn what_the_trainer_takes_over() {
        let screen = |volume, cursor_scale| ForTrainer {
            width: Some(2560),
            height: Some(1440),
            window_mode: Some(2),
            volume,
            cursor_scale,
        };
        assert_eq!(find_for_trainer(CFG, PERSISTED), screen(None, None));
        let more = "[Volume]\nMasterVolume=0.5\nSfxVolume=0.25\nSfxMute=0\n";
        let general = CFG.replace("Something=secret", "CursorScale=0.7500");
        let of = |volume: &str| find_for_trainer(&format!("{general}{volume}"), "");
        assert_eq!(of(more), screen(Some(0.125), Some(0.75)));
        let muted = more.replace("SfxMute=0", "SfxMute=1");
        assert_eq!(of(&muted), screen(Some(0.), Some(0.75)));
        let odd = more.replace("0.25", "25");
        assert_eq!(of(&odd), screen(None, Some(0.75)), "no such volume");
        assert_eq!(find_for_trainer("", "[1]"), ForTrainer::default());
    }

    #[test]
    fn only_what_places_the_minimap_and_the_hud() {
        use Setting::*;
        let both = [
            (MinimapScale, 15_000),
            (MinimapFlipped, 10_000),
            (HudScale, 3_300),
            (Width, 25_600_000),
            (Height, 14_400_000),
            (WindowMode, 20_000),
            (CameraLockMode, 0),
            (CameraMode, 10_000),
            (DynamicCameraLockMode, 20_000),
            (ScrollSpeed, 5_000),
        ];
        assert_eq!(find(CFG, PERSISTED), both);
        assert_eq!(find("", PERSISTED).len(), 6, "the other file alone");
    }
    #[test]
    fn a_file_that_is_missing_or_different_says_nothing() {
        for other in [
            "",
            "[HUD",
            "{}",
            "[1]",
            r#"{"files":[{"name":"Game.cfg"}]}"#,
        ] {
            assert_eq!(find(other, other), []);
        }
        assert_eq!(find("[HUD]\nMinimapScale=NaN\nGlobalScale=-1", ""), []);
        assert_eq!(read(Path::new("/nowhere/at/all")), []);
    }

    #[test]
    fn the_trainers_keys_and_no_other() {
        let ini = "[GameEvents]\r\nevtPlayerAttackMoveClick=[a]\r\nevtShowCharacterMenu=[a]\r\nevtPlayerStopPosition=\r\nevtCastSpell1=[q]\r\n[Other]\r\nevtPlayerAttackMove=[x]\r\n";
        let persisted = r#"{"files":[{"name":"Input.ini","sections":[{"name":"GameEvents","settings":[
            {"name":"evtShowCharacterMenu","value":"[c]"},{"name":"evtPlayerHoldPosition","value":"[Shift][Button 5],[s]"},{"name":"evtChatHistory","value":"[z]"}]}]}]}"#;
        let is = |all: &[(&str, &str)]| {
            all.iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>()
        };
        let all = [
            ("evtPlayerAttackMoveClick", "[a]"),
            ("evtPlayerHoldPosition", "[Shift][Button 5],[s]"),
            ("evtPlayerStopPosition", ""),
            ("evtShowCharacterMenu", "[a]"),
        ];
        assert_eq!(find_keys(ini, persisted), is(&all));
        assert!(find_keys("", "{}").is_empty());
        assert!(keys_for_trainer(Path::new("/nowhere/at/all")).is_empty());
    }
}
