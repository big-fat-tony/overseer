//! Where the mouse is, and whether one of the camera's keys is down, while the game's window is in
//! front. Asks Windows what any program may ask;
//! hooks nothing and touches neither the game nor the mouse.

#[cfg(windows)]
mod imp {
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::HiDpi::{
        GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetCursorPos, GetForegroundWindow, IsIconic,
    };

    use crate::adapters::outbound::game_window;
    use crate::application::features::cursor::format::{Action, Why, Window};
    use crate::application::features::cursor::keys::Keys;
    use crate::application::features::cursor::watch::{place, Look};

    /// How often to look for the game's window while another one is in front.
    const FIND_EVERY: Duration = Duration::from_secs(1);

    /// Belongs to the thread that made it.
    pub struct Mouse {
        game: Option<HWND>,
        found: Instant,
        keys: Keys,
        /// The camera's keys that were down at the last look.
        pub held: Vec<Action>,
    }

    impl Mouse {
        pub fn new() -> Self {
            // every number below in real pixels, whatever the scaling; only for this thread
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            Self {
                game: game_window::find(),
                found: Instant::now(),
                keys: Keys::default(),
                held: Vec::new(),
            }
        }

        pub fn watch(&mut self, keys: Keys) {
            self.keys = keys;
            self.keys.away();
        }

        pub fn look(&mut self) -> Look {
            let look = self.look_once();
            if !matches!(look, Look::Here(..) | Look::Not(Why::Outside)) {
                self.keys.away();
                self.held.clear();
            }
            look
        }

        fn look_once(&mut self) -> Look {
            let front = unsafe { GetForegroundWindow() };
            if self.game != Some(front) && self.found.elapsed() >= FIND_EVERY {
                self.game = game_window::find();
                self.found = Instant::now();
            }
            let Some(game) = self.game else {
                return Look::Not(Why::NoWindow);
            };
            if game != front {
                let small = unsafe { IsIconic(game) }.as_bool();
                return Look::Not(if small {
                    Why::NoWindow
                } else {
                    Why::OtherWindow
                });
            }
            let (mut at, mut corner, mut size) =
                (POINT::default(), POINT::default(), RECT::default());
            if unsafe { GetCursorPos(&mut at) }.is_err() {
                return Look::Not(Why::NotTold);
            }
            let inside = unsafe { GetClientRect(game, &mut size) }.is_ok()
                && unsafe { ClientToScreen(game, &mut corner) }.as_bool();
            if !inside {
                return Look::Not(Why::NoWindow);
            }
            let dpi = unsafe { GetDpiForWindow(game) };
            // the highest bit: down at this moment
            self.held = self
                .keys
                .held(|k| unsafe { GetAsyncKeyState(k.into()) } < 0);
            // another window came in between: neither was the game's
            if unsafe { GetForegroundWindow() } != game {
                return Look::Not(Why::OtherWindow);
            }
            let window = Window {
                x: corner.x,
                y: corner.y,
                w: size.right.max(0) as u32,
                h: size.bottom.max(0) as u32,
                dpi,
            };
            place(at.x, at.y, window)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use crate::application::features::cursor::format::{Action, Why};
    use crate::application::features::cursor::keys::Keys;
    use crate::application::features::cursor::watch::Look;

    pub struct Mouse {
        pub held: Vec<Action>,
    }

    impl Mouse {
        pub fn new() -> Self {
            Mouse { held: Vec::new() }
        }
        pub fn watch(&mut self, _: Keys) {}
        pub fn look(&mut self) -> Look {
            Look::Not(Why::NoWindow)
        }
    }
}

pub use imp::Mouse;
