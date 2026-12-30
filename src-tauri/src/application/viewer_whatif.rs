//! "What if this misses?" in a fight of the 3D viewer. Overseer calculates nothing here: the program that decodes replays (`decode.rs`) is asked as
//!
//! `TOOL whatif FILE --at=MS --click=PLAYER:WHAT ...`
//!
//! and what it prints goes to the page as it is. The page knows the form (`viewer/crates/player/src/whatif.rs`).
//!
//! In the same way `TOOL stats FILE` says everybody's exact stats, for a game that was made before its file had them.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::watch;

use crate::application::features::replays::decode::{quiet, stop};
use crate::application::features::wad_swap::service::game_running;
use crate::application::replay_viewer::ViewerFiles;

/// It answers in a few milliseconds; whoever waits longer than this has clicked on.
const PATIENCE: Duration = Duration::from_secs(2);
/// Nobody waits for the stats: the replay is there already.
const STATS_PATIENCE: Duration = Duration::from_secs(20);
/// Ten players with all they have are fewer.
const MOST: usize = 200;

/// The number of the newest question: a new one ends the one before it.
pub struct Newest(watch::Sender<u64>);
impl Default for Newest {
    fn default() -> Self {
        Newest(watch::channel(0).0)
    }
}
impl Newest {
    /// Ends when somebody asks again.
    fn ask(&self) -> watch::Receiver<u64> {
        self.0.send_modify(|n| *n += 1);
        self.0.subscribe()
    }
}

/// "4:2", "4:whole", "4:aim", players from 1 to 10.
fn is_click(s: &str) -> bool {
    let Some((player, what)) = s.split_once(':') else {
        return false;
    };
    let number = |s: &str| (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    number(player)
        && (1..=10).contains(&player.parse().unwrap_or(0))
        && (matches!(what, "whole" | "aim") || number(what))
}

fn arguments(at: u32, clicks: &[String]) -> Result<Vec<String>, String> {
    if clicks.len() > MOST || !clicks.iter().all(|c| is_click(c)) {
        return Err("This can't be changed in a fight".into());
    }
    let clicks = clicks.iter().map(|c| format!("--click={c}"));
    Ok(std::iter::once(format!("--at={at}"))
        .chain(clicks)
        .collect())
}

/// What the page says when the program gave no answer.
fn why(said: &str) -> String {
    if said.contains("unrecognized subcommand") {
        return "Not available yet: the program that decodes replays is still an older one".into();
    }
    let first = said.lines().map(str::trim).find(|l| !l.is_empty());
    let first = first.map(|l| l.trim_start_matches("Error: "));
    first.unwrap_or("The program did not say why").to_string()
}

async fn all(from: Option<impl AsyncRead + Unpin>) -> String {
    let mut said = vec![];
    if let Some(mut f) = from {
        let _ = f.read_to_end(&mut said).await;
    }
    String::from_utf8_lossy(&said).into_owned()
}

async fn answer(
    tool: &Path,
    what: &str,
    game: &Path,
    args: &[String],
    patience: Duration,
    mut newer: watch::Receiver<u64>,
) -> Result<String, String> {
    let mut command = Command::new(tool);
    command.arg(what).arg(game).args(args);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    quiet(&mut command, true);
    let mut child = command
        .spawn()
        .map_err(|e| format!("The program does not start: {e}"))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let late = tokio::select! {
        (said, trouble, end) = async { tokio::join!(all(out), all(err), child.wait()) } => {
            return match end {
                Ok(s) if s.success() => Ok(said),
                _ => Err(why(&trouble)),
            };
        }
        () = tokio::time::sleep(patience) => "This took too long to work out",
        _ = newer.changed() => "Asked again",
    };
    stop(&mut child).await;
    Err(late.into())
}

/// A fight of a decoded game once more with what was clicked in it: the program's answer, as JSON.
#[tauri::command]
pub async fn viewer_what_if(
    app: AppHandle,
    newest: State<'_, Newest>,
    game_id: u64,
    at: u32,
    clicks: Vec<String>,
) -> Result<String, String> {
    let args = arguments(at, &clicks)?;
    let newer = newest.ask();
    let files = app.state::<ViewerFiles>().inner().clone();
    // (the first look for the folder goes over the drives)
    let found = tauri::async_runtime::spawn_blocking(move || (files.tool(), files.game(game_id)));
    let (tool, game) = found.await.map_err(|e| e.to_string())?;
    let tool = tool.ok_or("The program that decodes replays is not on this computer")?;
    answer(&tool, "whatif", &game, &args, PATIENCE, newer).await
}

/// Everybody's exact stats in a decoded game, as JSON for the viewer. The program reads them from what decoding left behind; nothing is decoded or saved.
#[tauri::command]
pub async fn viewer_stats(app: AppHandle, game_id: u64) -> Result<String, String> {
    let files = app.state::<ViewerFiles>().inner().clone();
    let found = tauri::async_runtime::spawn_blocking(move || {
        (!game_running()).then(|| (files.tool(), files.game(game_id)))
    });
    let found = found.await.map_err(|e| e.to_string())?;
    let (tool, game) = found.ok_or("Not while a game is running")?;
    let tool = tool.ok_or("The program that decodes replays is not on this computer")?;
    // (nothing ends it early)
    let alone = Newest::default();
    answer(&tool, "stats", &game, &[], STATS_PATIENCE, alone.ask()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clicks_become_arguments() {
        let ok = ["4:2".to_string(), "10:whole".into(), "9:aim".into()];
        let args = arguments(70_250, &ok).unwrap();
        assert_eq!(
            args,
            [
                "--at=70250",
                "--click=4:2",
                "--click=10:whole",
                "--click=9:aim"
            ]
        );
        for bad in [
            "",
            "4",
            "0:1",
            "11:1",
            "4:",
            "4:all",
            "4:2 --decoder=x",
            "+4:2",
            "4:123",
        ] {
            assert!(arguments(0, &[bad.into()]).is_err(), "{bad}");
        }
        assert!(arguments(0, &vec!["4:2".into(); MOST + 1]).is_err());
    }

    #[test]
    fn the_page_hears_why_there_is_no_answer() {
        assert_eq!(
            why("Error: Error: no fight at 5 ms\n\nCaused by: x"),
            "no fight at 5 ms"
        );
        assert_eq!(
            why("error: unrecognized subcommand 'whatif'\n\nUsage: ovr"),
            "Not available yet: the program that decodes replays is still an older one"
        );
        assert_eq!(why("\n"), "The program did not say why");
    }

    #[cfg(unix)]
    mod with_a_program {
        use super::*;

        /// A script in the program's place.
        async fn run(
            name: &str,
            script: &str,
            patience: u64,
            again: bool,
        ) -> Result<String, String> {
            let newest = Newest::default();
            let tool =
                std::env::temp_dir().join(format!("overseer-whatif-{name}-{}", std::process::id()));
            std::fs::write(&tool, format!("#!/bin/sh\n{script}\n")).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
            let newer = newest.ask();
            if again {
                let _ = newest.ask();
            }
            let args = ["--at=5".to_string()];
            let said = answer(
                &tool,
                "whatif",
                Path::new("7.ovr"),
                &args,
                Duration::from_millis(patience),
                newer,
            )
            .await;
            std::fs::remove_file(&tool).unwrap();
            said
        }

        #[tokio::test]
        async fn what_it_prints_is_the_answer() {
            let said = run("good", "echo \"$@\"", 5000, false).await;
            assert_eq!(said.unwrap(), "whatif 7.ovr --at=5\n");
            let said = run("bad", "echo 'Error: no fight' >&2; exit 1", 5000, false).await;
            assert_eq!(said.unwrap_err(), "no fight");
        }

        #[tokio::test]
        async fn nobody_waits_for_a_slow_or_an_old_one() {
            let slow = run("slow", "sleep 5", 20, false).await;
            assert_eq!(slow.unwrap_err(), "This took too long to work out");
            let old = run("old", "sleep 5", 5000, true).await;
            assert_eq!(old.unwrap_err(), "Asked again");
        }
    }
}
