//! Live review overlay, in process: decodes a recording just ahead of the playhead, runs the vision
//! models (ONNX, exported by tools/*/export_onnx.py) and the overlay logic ported from tools/live,
//! and streams the same JSON lines the Python service did (see tools/live/live.py's docstring).

// Parts of the port the overlay does not use yet are kept for parity with tools/live; the numeric
// ports index arrays the way the Python/OpenCV originals do.
#![allow(dead_code, clippy::needless_range_loop)]

// Its own crate so dev builds can optimise it (the image code is ~10x slower unoptimised and
// would fall behind the video): see [profile.dev.package.overseer-live] in src-tauri/Cargo.toml.

use std::sync::{Mutex, MutexGuard};

/// Locks a mutex, taking the data as it is if a thread panicked while holding it.
pub trait LockExt<T> {
    fn lock_or_recover(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_or_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub mod abilities;
pub mod bars;
pub mod bytetrack;
pub mod camera;
pub mod castfeat;
pub mod decode;
pub mod engine;
pub mod hb;
pub mod hooks;
pub mod identity;
pub mod image;
pub mod jungle;
pub mod jungle_badge;
pub mod jungle_track;
pub mod lanes;
pub mod lasthits;
pub mod livecore;
pub mod minimap;
pub mod minion_cv;
pub mod minion_smooth;
pub mod minions;
pub mod objects;
pub mod onnx;
pub mod pan;
pub mod playerstats;
pub mod spacing;
pub mod ui;
pub mod waves;
pub mod yolo;
