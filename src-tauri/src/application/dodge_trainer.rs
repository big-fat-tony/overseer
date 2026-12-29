//! What the dodge trainer takes over from the game's settings on this computer: how large its picture
//! and its cursor are, and how loud it is. League's files are only read.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::application::features::cursor::settings;
use crate::application::features::replays::fetched::{chroma_list, Fetched};
use crate::application::features::wad_swap::service::{game_root, WadSwapService};
use crate::application::replay_viewer::ViewerFiles;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameScreen {
    width: i32,
    height: i32,
    /// The game has a window that does not fill the screen.
    windowed: bool,
    /// How loud its effects are, 0 to 1.
    volume: Option<f64>,
    /// How large it draws its cursor, as its settings count that.
    cursor: Option<f64>,
    /// The keys the trainer has too: what the game calls it, and its value there.
    keys: BTreeMap<String, String>,
}

fn screen(config: &Path) -> Option<GameScreen> {
    let all = settings::for_trainer(config);
    let (width, height) = (all.width?, all.height?);
    (width >= 640 && height >= 480).then_some(GameScreen {
        width,
        height,
        // (0: full screen, 1: a window, 2: without borders)
        windowed: all.window_mode == Some(1),
        volume: all.volume,
        cursor: all.cursor_scale,
        keys: settings::keys_for_trainer(config),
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

/// Puts the list of chromas where the trainer reads it, before that opens.
#[tauri::command]
pub async fn dodge_chromas(app: AppHandle) -> Result<(), String> {
    let me = app.clone();
    let tool = tauri::async_runtime::spawn_blocking(move || me.state::<ViewerFiles>().tool());
    let tool = tool.await.map_err(|e| e.to_string())?;
    chroma_list(tool.as_deref()).await;
    Ok(())
}

/// Gets the file of one chroma, if it is not here. An error is a line for the player.
#[tauri::command]
pub async fn dodge_chroma(app: AppHandle, champion: String, skin: u32) -> Result<(), String> {
    let me = app.clone();
    let files = tauri::async_runtime::spawn_blocking(move || {
        let files = me.state::<ViewerFiles>();
        (files.tool(), files.spare(), files.file_server())
    });
    let (tool, spare, server) = files.await.map_err(|e| e.to_string())?;
    let fetched = app.state::<Fetched>();
    fetched
        .chroma(tool.as_deref(), &spare, server, &champion, skin)
        .await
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
                volume: None,
                cursor: None,
                keys: BTreeMap::new(),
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
        let loud =
            "Width=800\nHeight=600\nCursorScale=0.5\n[Volume]\nMasterVolume=0.5\nSfxVolume=0.25\n";
        let all = of(&format!("[General]\n{loud}")).unwrap();
        assert_eq!((all.volume, all.cursor), (Some(0.125), Some(0.5)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
