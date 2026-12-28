//! The League game window, which the recorder captures.

#[cfg(windows)]
pub const WINDOW_TITLE: &str = "League of Legends (TM) Client";
#[cfg(windows)]
pub const WINDOW_CLASS: &str = "RiotWindowClass";
/// The game's process name.
#[cfg(windows)]
pub const WINDOW_PROCESS: &str = "League of Legends.exe";
#[cfg(not(windows))]
pub const WINDOW_PROCESS: &str = "LeagueofLegends";

#[cfg(windows)]
mod imp {
    use super::{WINDOW_CLASS, WINDOW_TITLE};
    use windows::core::PCSTR;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowA, GetClientRect};

    pub fn find() -> Option<HWND> {
        let title = format!("{WINDOW_TITLE}\0");
        let class = format!("{WINDOW_CLASS}\0");
        unsafe { FindWindowA(PCSTR(class.as_ptr()), PCSTR(title.as_ptr())) }.ok()
    }

    pub fn exists() -> bool {
        find().is_some()
    }

    pub fn client_size() -> Option<(u32, u32)> {
        let hwnd = find()?;
        let mut rect = RECT::default();
        unsafe { GetClientRect(hwnd, &mut rect) }.ok()?;
        // right after the window is created (and while minimized) it reports a tiny or empty size
        (rect.right > 1 && rect.bottom > 1).then_some((rect.right as u32, rect.bottom as u32))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn exists() -> bool {
        false
    }
    pub fn client_size() -> Option<(u32, u32)> {
        None
    }
}

#[cfg(windows)]
pub(super) use imp::find;

/// Is the game window open (minimized counts)?
pub fn exists() -> bool {
    imp::exists()
}

/// Client-area size of the game window, when it is open and not minimized.
pub fn client_size() -> Option<(u32, u32)> {
    imp::client_size()
}
