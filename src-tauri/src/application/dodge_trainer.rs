//! What the dodge trainer takes over from the game on this computer: how large its picture is.
//! League's files are only read.

use std::path::Path;
use std::sync::Arc;

use ovr_mouse::format::Setting;
use serde::Serialize;
use tauri::State;

use crate::application::features::cursor::settings;
use crate::application::features::wad_swap::service::{game_root, WadSwapService};

/// What League keeps its numbers in.
const ONE: i32 = 10_000;

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameScreen {
    width: i32,
    height: i32,
    /// The game has a window that does not fill the screen.
    windowed: bool,
}

fn screen(config: &Path) -> Option<GameScreen> {
    let all = settings::read(config);
    let of = |s: Setting| all.iter().find(|x| x.0 == s).map(|x| x.1 / ONE);
    let (width, height) = (of(Setting::Width)?, of(Setting::Height)?);
    // (0: full screen, 1: a window, 2: without borders)
    let windowed = of(Setting::WindowMode) == Some(1);
    (width >= 640 && height >= 480).then_some(GameScreen {
        width,
        height,
        windowed,
    })
}

/// How large the game's picture is; None: League was not found, or never started.
#[tauri::command]
pub async fn dodge_screen(
    league: State<'_, Arc<WadSwapService>>,
) -> Result<Option<GameScreen>, String> {
    let Some(install) = league.league_folder().await else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || screen(&game_root(&install).join("Config")))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_as_large_as_the_game() {
        let dir = std::env::temp_dir().join(format!("overseer-dodge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let of = |cfg: &str| {
            std::fs::write(dir.join("game.cfg"), cfg).unwrap();
            screen(&dir)
        };
        let is = |width, height, windowed| {
            Some(GameScreen {
                width,
                height,
                windowed,
            })
        };
        assert_eq!(
            of("[General]\nWidth=2560\nHeight=1440\nWindowMode=2\n"),
            is(2560, 1440, false)
        );
        assert_eq!(
            of("[General]\nWidth=1280\nHeight=720\nWindowMode=1\n"),
            is(1280, 720, true)
        );
        assert_eq!(of("[General]\nWidth=0\nHeight=0\n"), None);
        assert_eq!(of(""), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
