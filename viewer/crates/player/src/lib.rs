//! What is true at any moment of a replay (`Replay`), and the clock and camera of a viewer. No browser in here: everything can be tested as it is.
mod body;
mod camera;
mod clock;
mod eyes;
mod now;
mod replay;
pub mod room;
pub mod words;
pub use body::{recalled, walks_on, ChampionBody, Swing, UnitBody};
pub use camera::Camera;
pub use clock::{Clock, SPEEDS};
pub use eyes::Eye;
pub use now::{BuildingNow, ChampionNow, Score, ShotNow, UnitNow};
pub use ovr_format as format;
pub use replay::Replay;
