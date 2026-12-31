//! Which programs run, and one of our own held. The list opens none of them: the game's process is
//! nothing that Overseer needs to look into, only whether it is there.

use std::path::PathBuf;

use super::game_window::WINDOW_PROCESS;

/// The League client's process, which knows where League is.
#[cfg(windows)]
pub const CLIENT: &str = "LeagueClientUx.exe";
#[cfg(not(windows))]
pub const CLIENT: &str = "LeagueClientUx";

#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub id: u32,
    pub parent: u32,
    pub name: String,
}

impl Listed {
    pub fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }
}

pub fn list() -> Vec<Listed> {
    imp::list()
}

/// Whether the game itself is open, played or watched. It is only looked for by its name.
pub fn game_running() -> bool {
    list().iter().any(|p| p.is(WINDOW_PROCESS))
}

/// The program a process runs. This opens it, so never for the game.
pub fn path_of(id: u32) -> Option<PathBuf> {
    imp::Held::open(id, false)?.path()
}

/// One of our own processes, which can be ended. No other one gets its id while it is held.
pub struct Held(imp::Held);

impl Held {
    pub fn open(id: u32) -> Option<Self> {
        imp::Held::open(id, true).map(Self)
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.0.path()
    }

    /// It is over. False too when that can't be told. Never waits.
    pub fn ended(&self) -> bool {
        self.0.ended(0)
    }

    /// Ends it as it is: it gets no say in it, and Windows takes it for no crash. It is over when
    /// this returns.
    pub fn end(&self) -> anyhow::Result<()> {
        self.0.end()
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::{c_void, OsString};
    use std::io::Error;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;

    use super::Listed;

    type Handle = *mut c_void;

    /// PROCESSENTRY32W of tlhelp32.h. (Declared here, as the `windows` crate has these calls only
    /// with features that would have it compiled again for every build.)
    #[repr(C)]
    struct Entry {
        size: u32,
        usage: u32,
        id: u32,
        heap: usize,
        module: u32,
        threads: u32,
        parent: u32,
        priority: i32,
        flags: u32,
        name: [u16; 260],
    }
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(size_of::<Entry>() == 568);

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, id: u32) -> Handle;
        fn Process32FirstW(list: Handle, entry: *mut Entry) -> i32;
        fn Process32NextW(list: Handle, entry: *mut Entry) -> i32;
        fn OpenProcess(rights: u32, inherit: i32, id: u32) -> Handle;
        fn QueryFullProcessImageNameW(p: Handle, how: u32, name: *mut u16, len: *mut u32) -> i32;
        fn TerminateProcess(p: Handle, code: u32) -> i32;
        fn WaitForSingleObject(p: Handle, ms: u32) -> u32;
        fn CloseHandle(h: Handle) -> i32;
    }

    const SNAPSHOT_OF_PROCESSES: u32 = 2;
    const QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const TERMINATE: u32 = 1;
    const SYNCHRONIZE: u32 = 0x10_0000;
    const ENDED: u32 = 0;

    /// Closed when it is dropped.
    pub struct Held(Handle);
    // SAFETY: a handle belongs to the whole program, and these calls may come from any thread.
    unsafe impl Send for Held {}
    unsafe impl Sync for Held {}
    impl Drop for Held {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn list() -> Vec<Listed> {
        let mut all = Vec::new();
        let snapshot = unsafe { CreateToolhelp32Snapshot(SNAPSHOT_OF_PROCESSES, 0) };
        // (INVALID_HANDLE_VALUE)
        if snapshot as isize == -1 {
            return all;
        }
        let snapshot = Held(snapshot);
        // SAFETY: all of it is numbers, for which zero is fine
        let mut entry: Entry = unsafe { std::mem::zeroed() };
        entry.size = size_of::<Entry>() as u32;
        let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) };
        while more != 0 {
            let len = entry.name.iter().position(|c| *c == 0);
            let name = &entry.name[..len.unwrap_or(entry.name.len())];
            all.push(Listed {
                id: entry.id,
                parent: entry.parent,
                name: String::from_utf16_lossy(name),
            });
            more = unsafe { Process32NextW(snapshot.0, &mut entry) };
        }
        all
    }

    impl Held {
        pub fn open(id: u32, to_end: bool) -> Option<Self> {
            let more = if to_end { TERMINATE | SYNCHRONIZE } else { 0 };
            let handle = unsafe { OpenProcess(QUERY_LIMITED_INFORMATION | more, 0, id) };
            (!handle.is_null()).then_some(Self(handle))
        }

        pub fn path(&self) -> Option<PathBuf> {
            let mut name = [0u16; 1024];
            let mut len = name.len() as u32;
            let got = unsafe { QueryFullProcessImageNameW(self.0, 0, name.as_mut_ptr(), &mut len) };
            (got != 0).then(|| OsString::from_wide(&name[..len as usize]).into())
        }

        pub fn ended(&self, ms: u32) -> bool {
            unsafe { WaitForSingleObject(self.0, ms) == ENDED }
        }

        pub fn end(&self) -> anyhow::Result<()> {
            if !self.ended(0) && unsafe { TerminateProcess(self.0, 1) } == 0 {
                let why = Error::last_os_error();
                // (it may just have ended by itself)
                anyhow::ensure!(self.ended(0), "it could not be ended: {why}");
            }
            anyhow::ensure!(self.ended(2000), "it is still there");
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::{Path, PathBuf};

    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    use super::Listed;

    fn look(which: ProcessesToUpdate) -> System {
        let mut all = System::new();
        let what = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always);
        all.refresh_processes_specifics(which, true, what);
        all
    }

    pub fn list() -> Vec<Listed> {
        (look(ProcessesToUpdate::All).processes().values())
            .map(|p| Listed {
                id: p.pid().as_u32(),
                parent: p.parent().map_or(0, Pid::as_u32),
                name: p.name().to_string_lossy().into_owned(),
            })
            .collect()
    }

    pub struct Held(Pid);

    impl Held {
        pub fn open(id: u32, _to_end: bool) -> Option<Self> {
            Some(Self(Pid::from_u32(id)))
        }

        pub fn path(&self) -> Option<PathBuf> {
            let all = look(ProcessesToUpdate::Some(&[self.0]));
            all.process(self.0)?.exe().map(Path::to_path_buf)
        }

        pub fn ended(&self, _ms: u32) -> bool {
            let all = look(ProcessesToUpdate::Some(&[self.0]));
            all.process(self.0).is_none()
        }

        pub fn end(&self) -> anyhow::Result<()> {
            let all = look(ProcessesToUpdate::Some(&[self.0]));
            let gone = all.process(self.0).is_none_or(sysinfo::Process::kill);
            anyhow::ensure!(gone, "it could not be ended");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs on Windows too, where it tries the calls declared above.
    #[test]
    fn this_process_is_in_the_list_with_its_program() {
        let me = std::process::id();
        let all = list();
        let found = all.iter().find(|p| p.id == me).unwrap();
        let exe = std::env::current_exe().unwrap().canonicalize().unwrap();
        assert_eq!(path_of(me).unwrap().canonicalize().unwrap(), exe);
        assert!(!found.name.is_empty() && found.is(&found.name.to_uppercase()));
    }

    /// `sysinfo` opens every process for its list, on Windows with the right to read their memory.
    #[test]
    fn nothing_else_lists_processes() {
        fn look(folder: &std::path::Path, found: &mut Vec<String>) {
            for file in std::fs::read_dir(folder).unwrap().flatten() {
                let path = file.path();
                if path.is_dir() {
                    // (the skin changer still does it its own way)
                    if !path.ends_with("features/wad_swap") {
                        look(&path, found);
                    }
                } else if path.extension().is_some_and(|e| e == "rs") {
                    // (Git writes the files with \r\n on Windows)
                    let text = std::fs::read_to_string(&path).unwrap().replace('\r', "");
                    // (its list of drives is another matter)
                    let uses = |l: &&str| l.contains("sysinfo") && !l.contains("Disks");
                    let on_windows = match path.ends_with("outbound/processes.rs") {
                        true => text.split("#[cfg(not(windows))]\nmod imp").next().unwrap(),
                        false => &text,
                    };
                    if on_windows.lines().any(|l| uses(&l)) {
                        found.push(path.display().to_string());
                    }
                }
            }
        }
        let mut found = Vec::new();
        look(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src"),
            &mut found,
        );
        assert_eq!(found, Vec::<String>::new());
    }
}
