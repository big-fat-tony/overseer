//! Where the player's own mouse was while they played, as Overseer saved it (`src-tauri/src/application/features/cursor`): a place on their screen, and with
//! what they ordered (`view`) where on the map their camera stood.
mod clock;
pub mod format;
mod mine;
mod pieces;
mod show;
mod track;
pub mod view;

pub use mine::{Game, Mine, Place, EVERY};
pub use pieces::Pieces;
pub use show::{Saved, Shown, TRAIL_MS};
pub use track::{Spot, Track};
