//! The few of the game's own settings that say where the minimap and the HUD stood on the screen, and
//! how the camera was set.
//! Read once when a recording begins, from League's settings files, which are only opened for
//! reading. Everything else in them (chat, keys, sound) is passed over. A missing or unknown file
//! or value is no trouble: it is left out.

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

/// One of the other settings that is a number, by its name in whichever section it stands.
pub fn named(config: &Path, name: &str) -> Option<f64> {
    let cfg = text(&config.join("game.cfg"));
    let persisted = text(&config.join("PersistedSettings.json"));
    find_named(&cfg, &persisted, name)
}

fn find_named(cfg: &str, persisted: &str, name: &str) -> Option<f64> {
    let number = |v: &str| v.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let same = |n: &str| n.trim().eq_ignore_ascii_case(name);
    let in_cfg = cfg
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|l| same(l.0))
        .and_then(|l| number(l.1));
    in_cfg.or_else(|| {
        let all: Value = serde_json::from_str(persisted).ok()?;
        let files = all["files"].as_array()?.iter();
        files
            .filter(|f| {
                f["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case("Game.cfg"))
            })
            .flat_map(|f| f["sections"].as_array().into_iter().flatten())
            .flat_map(|s| s["settings"].as_array().into_iter().flatten())
            .find(|s| s["name"].as_str().is_some_and(same))
            .and_then(|s| number(s["value"].as_str()?))
    })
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
    fn one_setting_by_its_name() {
        let of = |name| find_named(CFG, PERSISTED, name);
        assert_eq!(of("minimapscale"), Some(1.5));
        assert_eq!(
            of("FlipMiniMap"),
            Some(1.),
            "what is no number there may be one here"
        );
        assert_eq!(of("GlobalScale"), Some(0.33), "not that of another file");
        assert_eq!(of("Something"), None);
        assert_eq!(find_named("", "", "GlobalScale"), None);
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
}
