use std::fs;
use std::path::PathBuf;

use crate::adapters::outbound::processes::{self, Listed};
use crate::domain::ports::{LockfileData, LockfilePort};

/// Set to anything: overseer leaves the League client alone, as if none ran. For trying out a build
/// beside the overseer that is in use.
const NO_LEAGUE: &str = "OVERSEER_NO_LEAGUE";

/// An error when this overseer is to leave the League client alone.
pub fn league_allowed() -> anyhow::Result<()> {
    anyhow::ensure!(std::env::var_os(NO_LEAGUE).is_none(), "{NO_LEAGUE} is set");
    Ok(())
}

pub struct LeagueLockfileProvider {
    explicit_path: Option<PathBuf>,
}

impl LeagueLockfileProvider {
    pub fn new(explicit_path: Option<PathBuf>) -> Self {
        Self { explicit_path }
    }

    fn find_lockfile_path(&self) -> anyhow::Result<PathBuf> {
        // 1. Explicit override
        if let Some(ref p) = self.explicit_path {
            if p.exists() {
                return Ok(p.clone());
            }
        }

        // 2. Scan processes
        if let Some(lf) = beside_client(&processes::list(), processes::path_of) {
            return Ok(lf);
        }

        // 3. Fallbacks
        let fallbacks = [
            PathBuf::from("C:/Riot Games/League of Legends/lockfile"),
            PathBuf::from("/Applications/League of Legends.app/Contents/LoL/lockfile"),
            dirs::home_dir()
                .unwrap_or_default()
                .join("AppData/Local/Riot Games/League of Legends/lockfile"),
        ];

        for p in fallbacks {
            if p.exists() {
                return Ok(p);
            }
        }

        Err(anyhow::anyhow!("LCU lockfile not found"))
    }
}

/// The lockfile where the running client is. None too when Windows does not say where that is.
fn beside_client(running: &[Listed], path_of: impl Fn(u32) -> Option<PathBuf>) -> Option<PathBuf> {
    let client = running.iter().filter(|p| p.is(processes::CLIENT));
    client.filter_map(|p| path_of(p.id)).find_map(|exe| {
        // next to the client on Windows; on macOS in Contents/LoL, a few folders up
        let mut near = exe.ancestors().skip(1).take(6);
        near.find_map(|dir| Some(dir.join("lockfile")).filter(|lf| lf.exists()))
    })
}

impl LockfilePort for LeagueLockfileProvider {
    fn read_lockfile(&self) -> anyhow::Result<LockfileData> {
        league_allowed()?;
        let path = self.find_lockfile_path()?;
        let content = fs::read_to_string(&path)?.trim().to_string();

        // Format: <name>:<pid>:<port>:<password>:<protocol>
        let mut parts = content.split(':');

        let _name = parts.next().unwrap_or(""); // ignored
        let _pid = parts.next().unwrap_or(""); // ignored
        let port = parts.next().unwrap_or("0").parse::<u16>()?;
        let password = parts.next().unwrap_or("").to_string();

        Ok(LockfileData { port, password })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_client_is_asked_where_it_is() {
        let league = std::env::temp_dir().join(format!("ovr-lockfile-{}", std::process::id()));
        std::fs::create_dir_all(league.join("a/b")).unwrap();
        std::fs::write(league.join("lockfile"), "").unwrap();
        let running = [(1, "League of Legends.exe"), (2, processes::CLIENT)].map(|(id, name)| {
            let name = name.into();
            let parent = 0;
            Listed { id, parent, name }
        });
        let asked = |id| {
            assert_eq!(id, 2, "the game is not opened");
            Some(league.join("a/b/client"))
        };
        assert_eq!(
            beside_client(&running, asked),
            Some(league.join("lockfile"))
        );
        // refused, or not running: the known folders are next
        assert_eq!(beside_client(&running, |_| None), None);
        assert_eq!(beside_client(&running[..1], asked), None);
        std::fs::remove_dir_all(league).unwrap();
    }
}
