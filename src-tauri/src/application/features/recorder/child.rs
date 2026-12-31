//! The recorder's process, found by who its parent is: the library that starts it keeps its id to
//! itself.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{anyhow, Result};

use crate::adapters::outbound::processes::{self, Held};

pub struct Child {
    exe: PathBuf,
    /// The ids that were there before.
    before: Vec<u32>,
    held: OnceLock<Held>,
}

impl Child {
    /// To be called just before the process of the program `exe` is started.
    pub fn before(exe: &Path) -> Self {
        Self {
            exe: exe.into(),
            before: ours(exe),
            held: OnceLock::new(),
        }
    }

    /// The one process of that program that this one started since. None when there isn't exactly
    /// one. Only that one is opened, and it is held from then on.
    pub fn found(&self) -> Option<&Held> {
        if self.held.get().is_none() {
            let mut new = ours(&self.exe);
            new.retain(|id| !self.before.contains(id));
            if let [id] = new[..] {
                let held = Held::open(id).filter(|p| self.runs_in(p));
                held.map(|p| self.held.set(p));
            }
        }
        self.held.get()
    }

    /// It has ended. False too when it was never found: this looks for nothing.
    pub fn gone(&self) -> bool {
        self.held.get().is_some_and(Held::ended)
    }

    fn runs_in(&self, process: &Held) -> bool {
        let path = process.path().and_then(|p| p.canonicalize().ok());
        path.is_some() && path == self.exe.canonicalize().ok()
    }

    /// Ends this process and no other.
    pub fn end(&self) -> Result<()> {
        let held = self.found();
        held.ok_or_else(|| anyhow!("its process is not known"))?
            .end()
    }
}

/// The processes with this program's name that this one started.
fn ours(exe: &Path) -> Vec<u32> {
    let name = exe.file_name().unwrap_or_default().to_string_lossy();
    let me = std::process::id();
    (processes::list().iter())
        .filter(|p| p.parent == me && p.is(&name))
        .map(|p| p.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    /// A program of the system that runs for a while by itself.
    fn waits() -> (PathBuf, &'static [&'static str]) {
        #[cfg(windows)]
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        #[cfg(windows)]
        return (system.join("ping.exe"), &["-n", "30", "127.0.0.1"]);
        #[cfg(not(windows))]
        ("/bin/sleep".into(), &["30"])
    }

    #[test]
    fn only_the_process_started_since_is_ended() {
        let (exe, args) = waits();
        let start = || {
            let mut new = Command::new(&exe);
            new.args(args).stdout(Stdio::null()).spawn().unwrap()
        };
        let mut older = start();
        let child = Child::before(&exe);
        assert!(child.found().is_none() && child.end().is_err() && !child.gone());
        let mut mine = start();
        assert!(child.found().is_some() && !child.gone());
        let mut later = start();
        child.end().unwrap();
        assert!(!mine.wait().unwrap().success() && child.gone());
        assert!(child.end().is_ok(), "gone already");
        for other in [&mut older, &mut later] {
            assert!(other.try_wait().unwrap().is_none(), "still runs");
            other.kill().unwrap();
            other.wait().unwrap();
        }
    }
}
