//! Keeps the mouse inside a window while a round of the dodge trainer runs in it (src/lib/dodge/mouse.js asks for it). Whatever
//! becomes of the page, the mouse is let go: when its window closes or is no longer in front, when the page is loaded anew, and when
//! it is silent for two seconds.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, State, WebviewWindow};

/// Only Windows can keep the cursor in a window. On the Mac the same call cuts the cursor off from the mouse: it would stand still.
const CAN: bool = cfg!(windows);
/// Where the trainer is played.
const WINDOWS: [&str; 2] = ["main", "dodge"];
/// The page says about twice a second that a round still runs.
const SILENT: Duration = Duration::from_secs(2);
const LOOK: Duration = Duration::from_millis(500);

/// What holds the mouse.
pub trait Mouse: Send + Sync {
    fn hold(&self, window: &str);
    fn free(&self);
}

pub struct Keeper<M> {
    mouse: M,
    can: bool,
    /// The window that holds it, and when its page last asked for that.
    held: Mutex<Option<(String, Instant)>>,
}

impl<M: Mouse> Keeper<M> {
    fn new(mouse: M, can: bool) -> Self {
        Self {
            mouse,
            can,
            held: Mutex::new(None),
        }
    }
    /// True: it was free until now, and somebody has to `look` from time to time.
    // (nothing here asks a window for anything while `held` is locked: that can wait for the main thread)
    fn hold(&self, window: &str, now: Instant) -> bool {
        if !self.can || !WINDOWS.contains(&window) {
            return false;
        }
        let was = self.held.lock().unwrap().replace((window.into(), now));
        self.mouse.hold(window);
        was.is_none()
    }
    fn free_if(&self, f: impl FnOnce(&str, Instant) -> bool) {
        let held = self.held.lock().unwrap().take_if(|(w, at)| f(w, *at));
        if held.is_some() {
            self.mouse.free();
        }
    }
    /// That window is gone, or its page, or the round in it.
    fn gone(&self, window: &str) {
        self.free_if(|w, _| w == window);
    }
    /// Lets go when the page is silent. False: it is free.
    fn look(&self, now: Instant) -> bool {
        self.free_if(|_, at| now.duration_since(at) >= SILENT);
        self.held.lock().unwrap().is_some()
    }
}

/// The real windows.
pub struct Windows(AppHandle);
impl Mouse for Windows {
    fn hold(&self, window: &str) {
        if let Some(Err(e)) = self
            .0
            .get_webview_window(window)
            .map(|w| w.set_cursor_grab(true))
        {
            log::warn!("dodge trainer: the mouse can't be kept in the window: {e}");
        }
    }
    fn free(&self) {
        // (whichever of them is in front: the one that held it may be closing)
        for w in self.0.webview_windows().values() {
            let _ = w.set_cursor_grab(false);
        }
    }
}
type Here = Arc<Keeper<Windows>>;

pub fn keeper(app: &AppHandle) -> Here {
    Arc::new(Keeper::new(Windows(app.clone()), CAN))
}

/// That window is closed or no longer in front, or its page is loaded anew.
pub fn gone(app: &AppHandle, window: &str) {
    if let Some(k) = app.try_state::<Here>() {
        k.gone(window);
    }
}

/// Whether the mouse is to stay in this window. The page asks again and again as long as it is.
#[tauri::command]
pub fn dodge_mouse(hold: bool, window: WebviewWindow, keeper: State<'_, Here>) {
    if !hold {
        return keeper.gone(window.label());
    }
    if keeper.hold(window.label(), Instant::now()) {
        let keeper = keeper.inner().clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(LOOK).await;
                if !keeper.look(Instant::now()) {
                    break;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Told(Mutex<Vec<String>>);
    impl Mouse for Told {
        fn hold(&self, window: &str) {
            self.0.lock().unwrap().push(window.into());
        }
        fn free(&self) {
            self.0.lock().unwrap().push("free".into());
        }
    }
    fn told(k: &Keeper<Told>) -> Vec<String> {
        k.mouse.0.lock().unwrap().clone()
    }
    fn held() -> (Keeper<Told>, Instant) {
        let (k, now) = (Keeper::new(Told::default(), true), Instant::now());
        assert!(k.hold("dodge", now));
        (k, now)
    }

    #[test]
    fn never_held_where_the_cursor_would_stand_still() {
        let k = Keeper::new(Told::default(), CAN);
        k.hold("main", Instant::now());
        assert_eq!(told(&k).len(), usize::from(cfg!(windows)));
        let k = Keeper::new(Told::default(), false);
        assert!(!k.hold("dodge", Instant::now()) && !k.look(Instant::now()));
        k.gone("dodge");
        assert!(told(&k).is_empty());
    }
    #[test]
    fn free_when_the_round_or_the_window_or_the_page_is_gone() {
        let (k, now) = held();
        k.gone("main");
        assert!(k.look(now));
        k.gone("dodge");
        k.gone("dodge");
        assert_eq!(told(&k), ["dodge", "free"]);
        assert!(!k.look(now));
    }
    #[test]
    fn free_when_the_page_is_silent() {
        let (k, now) = held();
        let later = now + Duration::from_millis(1500);
        assert!(!k.hold("dodge", later), "it is watched already");
        assert!(k.look(now + SILENT));
        assert!(!k.look(later + SILENT));
        assert_eq!(told(&k), ["dodge", "dodge", "free"]);
    }
    #[test]
    fn only_for_windows_with_the_trainer() {
        let k = Keeper::new(Told::default(), true);
        assert!(!k.hold("hud", Instant::now()) && told(&k).is_empty());
    }
}
