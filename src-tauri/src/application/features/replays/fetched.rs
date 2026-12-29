//! Files of the viewer's pack that come only when they are needed. The program that keeps the
//! decoder up to date gets them. It knows where they are and what each has to be, keeps them, and is
//! quick when they are here already. During a game it gets nothing.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::sync::Mutex;

use super::decode::{last_line, quiet};
use crate::application::features::recorder::room::Spare;

const NOT_FETCHED: &str = "This chroma could not be fetched";

/// One at a time.
#[derive(Default)]
pub struct Fetched(Mutex<()>);

impl Fetched {
    /// The sounds of these champions ("ashe", also "flash") that are here afterwards, as names in the
    /// pack: "sound/ashe.ova". Without them a replay is only quieter, so nothing here is an error.
    /// `tool`: the decoder, the program lies beside it. `spare`: what stays free for recordings.
    pub async fn sounds(
        &self,
        tool: Option<&Path>,
        spare: &Spare,
        champions: &[String],
    ) -> Vec<String> {
        if champions.is_empty() {
            return vec![];
        }
        let mut args = vec!["sounds"];
        for champion in champions {
            args.extend(["--champion", champion]);
        }
        self.ask(tool, spare, &args)
            .await
            .map_or(vec![], |said| here(&said))
    }

    /// The file of one chroma for the dodge trainer is here afterwards. An error is a line for the
    /// player.
    pub async fn chroma(
        &self,
        tool: Option<&Path>,
        spare: &Spare,
        champion: &str,
        skin: u32,
    ) -> Result<(), String> {
        let skin = skin.to_string();
        let args = ["chroma", "--champion", champion, "--skin", &skin];
        let done = self.ask(tool, spare, &args).await.map(|_| ());
        done.map_err(|why| why.unwrap_or_else(|| NOT_FETCHED.into()))
    }

    /// Waits for its turn, then see [`call`].
    async fn ask(
        &self,
        tool: Option<&Path>,
        spare: &Spare,
        args: &[&str],
    ) -> Result<String, Option<String>> {
        let _one = self.0.lock().await;
        call(tool, Some(spare), args).await
    }
}

/// The program has the list of chromas; it is in the pack afterwards, where the trainer reads it.
/// Fetches nothing, so it waits for no turn, and the trainer opens soon in any case.
pub async fn chroma_list(tool: Option<&Path>) {
    let _ = tokio::time::timeout(Duration::from_secs(3), call(tool, None, &["chromas"])).await;
}

/// Calls the program and gives what it wrote. If it fails: the last line that it wrote as an
/// error, when it ended with 1; then that line is for the player.
async fn call(
    tool: Option<&Path>,
    spare: Option<&Spare>,
    args: &[&str],
) -> Result<String, Option<String>> {
    let no = |why: &str| log::warn!("nothing fetched by ovr-bring {args:?}: {why}");
    let name = format!("ovr-bring{}", std::env::consts::EXE_SUFFIX);
    let program = tool.map(|t| t.with_file_name(name));
    let Some(program) = program.filter(|p| p.is_file()) else {
        no("it is not here");
        return Err(None);
    };
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    if let Some(spare) = spare {
        command.env("OVERSEER_RECORDINGS", &spare.recordings);
        command.env("OVERSEER_SPARE", spare.bytes.to_string());
    }
    quiet(&mut command, true);
    let done = command.output().await.map_err(|e| {
        no(&e.to_string());
        None
    })?;
    if done.status.success() {
        return Ok(String::from_utf8_lossy(&done.stdout).into_owned());
    }
    let why = last_line(&String::from_utf8_lossy(&done.stderr));
    no(&why);
    // (an older one, which does not know this yet, ends with 2)
    Err((done.status.code() == Some(1)).then_some(why))
}

fn here(said: &str) -> Vec<String> {
    let files = said.lines().filter_map(|l| l.strip_prefix("here "));
    files.map(|f| f.trim().to_string()).collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// A folder with this program where the decoder would be.
    fn with(name: &str, program: &str) -> PathBuf {
        let name = format!("overseer-fetched-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("ovr-bring");
        std::fs::write(&file, format!("#!/bin/sh\n{program}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        folder
    }
    fn names(all: &[&str]) -> Vec<String> {
        all.iter().map(|n| n.to_string()).collect()
    }

    fn spare() -> Spare {
        Spare {
            recordings: "D:/videos".into(),
            bytes: 7,
        }
    }

    /// The contract with the program: how it is called, and what it says.
    #[tokio::test]
    async fn the_program_is_called_and_heard() {
        let folder = with(
            "call",
            "echo \"$@ $OVERSEER_SPARE $OVERSEER_RECORDINGS\" > \"$(dirname \"$0\")/asked\"; echo here sound/ashe.ova; echo other; echo here sound/flash.ova",
        );
        let tool = folder.join("ovr");
        let all = Fetched::default();
        let files = all
            .sounds(Some(&tool), &spare(), &names(&["ashe", "flash"]))
            .await;
        assert_eq!(files, ["sound/ashe.ova", "sound/flash.ova"]);
        let asked = std::fs::read_to_string(folder.join("asked")).unwrap();
        assert_eq!(
            asked.trim(),
            "sounds --champion ashe --champion flash 7 D:/videos"
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn why_there_is_no_chroma_is_a_line_for_the_player() {
        let folder = with(
            "chroma",
            "echo \"$@\" > \"$(dirname \"$0\")/asked\"; [ $5 = 24 ] && exit 0; [ $5 = 25 ] && echo 'There is no such chroma' >&2; exit 1",
        );
        let tool = folder.join("ovr");
        let all = Fetched::default();
        assert_eq!(all.chroma(Some(&tool), &spare(), "ashe", 24).await, Ok(()));
        let asked = std::fs::read_to_string(folder.join("asked")).unwrap();
        assert_eq!(asked.trim(), "chroma --champion ashe --skin 24");
        let no = all.chroma(Some(&tool), &spare(), "ashe", 25).await;
        assert_eq!(no, Err("There is no such chroma".into()));
        std::fs::remove_dir_all(&folder).unwrap();
        let folder = with(
            "chroma-older",
            "echo 'For more information, try --help' >&2; exit 2",
        );
        for tool in [Some(folder.join("ovr")), None] {
            let no = all.chroma(tool.as_deref(), &spare(), "ashe", 24).await;
            assert_eq!(no, Err(NOT_FETCHED.into()));
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Also while something is being fetched.
    #[tokio::test]
    async fn the_list_of_chromas_waits_for_nothing() {
        let folder = with("list", "echo \"$@\" > \"$(dirname \"$0\")/asked\"");
        let all = Fetched::default();
        let _busy = all.0.lock().await;
        chroma_list(Some(&folder.join("ovr"))).await;
        let asked = std::fs::read_to_string(folder.join("asked")).unwrap();
        assert_eq!(asked.trim(), "chromas");
        std::fs::remove_dir_all(&folder).unwrap();
        chroma_list(None).await;
    }

    #[tokio::test]
    async fn without_the_program_or_with_an_older_one_there_are_none() {
        let folder = with(
            "older",
            "echo here sound/ashe.ova; echo unknown >&2; exit 2",
        );
        let tool = folder.join("ovr");
        let all = Fetched::default();
        let ashe = names(&["ashe"]);
        assert!(all.sounds(Some(&tool), &spare(), &ashe).await.is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
        for tool in [Some(tool.as_path()), None] {
            assert!(all.sounds(tool, &spare(), &ashe).await.is_empty());
        }
    }
}
