//! Marks each finished game as due for review, brings Overseer up with it, and (unless turned
//! off) cancels the queue while a review is due.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use super::book::{Objective, ReviewBook};
use crate::domain::ports::LcuApiPort;

const SEARCH: &str = "/lol-lobby/v2/lobby/matchmaking/search";

pub struct ReviewService {
    app: AppHandle,
    api: Arc<dyn LcuApiPort>,
    path: PathBuf,
    book: Mutex<ReviewBook>,
    block_queue: AtomicBool,
    /// The last gameflow phase seen: the queue is cancelled once per search, not per update.
    phase: Mutex<String>,
}

impl ReviewService {
    pub fn new(app: AppHandle, api: Arc<dyn LcuApiPort>, path: PathBuf) -> Arc<Self> {
        let book = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| {
                serde_json::from_str(&t)
                    .map_err(|e| log::warn!("Review: {} is unreadable: {e}", path.display()))
                    .ok()
            })
            .unwrap_or_default();
        Arc::new(Self {
            app,
            api,
            path,
            book: Mutex::new(book),
            block_queue: AtomicBool::new(true),
            phase: Mutex::new(String::new()),
        })
    }

    pub fn set_block_queue(&self, on: bool) {
        self.block_queue.store(on, Ordering::SeqCst);
    }

    pub fn blocks_queue(&self) -> bool {
        self.block_queue.load(Ordering::SeqCst)
    }

    pub fn book(&self) -> ReviewBook {
        self.book.lock().unwrap().clone()
    }

    fn change<T>(&self, f: impl FnOnce(&mut ReviewBook) -> T) -> T {
        let mut book = self.book.lock().unwrap();
        let out = f(&mut book);
        match serde_json::to_string_pretty(&*book) {
            Ok(text) => {
                if let Err(e) = std::fs::write(&self.path, text) {
                    log::warn!("Review: couldn't save {}: {e}", self.path.display());
                }
            }
            Err(e) => log::warn!("Review: couldn't save: {e}"),
        }
        let _ = self.app.emit("review-book", &*book);
        out
    }

    pub fn save(&self, review: Value) -> Result<(), String> {
        self.change(|b| b.save(review))
    }

    pub fn set_objective(&self, objective: Option<Objective>) {
        self.change(|b| b.set_objective(objective));
    }

    /// Brings the main window up.
    fn raise(&self) {
        if let Some(w) = self.app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    }

    /// Shows the main window on the review of `game_id`.
    fn call_up(&self, game_id: i64) {
        self.raise();
        let _ = self.app.emit("review-due", game_id);
    }

    pub fn on_gameflow_session(self: &Arc<Self>, session: &Value) {
        let phase = session.get("phase").and_then(Value::as_str).unwrap_or("");
        let data = session.get("gameData");
        let game_id = data
            .and_then(|d| d.get("gameId"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let queue_id = data
            .and_then(|d| d.get("queue"))
            .and_then(|q| q.get("id"))
            .and_then(Value::as_i64)
            .unwrap_or(-1);
        let custom = data
            .and_then(|d| d.get("isCustomGame"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let entered = {
            let mut last = self.phase.lock().unwrap();
            let entered = *last != phase;
            *last = phase.to_string();
            entered
        };

        match phase {
            // Custom games and the practice tool aren't worth a review.
            "PreEndOfGame" | "WaitingForStats" | "EndOfGame" if queue_id > 0 && !custom => {
                if self.change(|b| b.game_ended(game_id)) {
                    log::info!("Review: game {game_id} is due for review");
                    self.call_up(game_id);
                }
            }
            "Matchmaking" if entered && self.blocks_queue() => {
                let Some(&due) = self.book.lock().unwrap().pending.first() else {
                    return;
                };
                log::info!("Review: game {due} isn't reviewed; cancelling the queue");
                let me = self.clone();
                tokio::spawn(async move {
                    if let Err(e) = me.api.delete(SEARCH).await {
                        log::warn!("Review: couldn't cancel the queue: {e}");
                    }
                });
                // the page says why the queue stopped and leads to the review from there
                self.raise();
                let _ = self.app.emit("review-queue-held", due);
            }
            _ => {}
        }
    }
}
