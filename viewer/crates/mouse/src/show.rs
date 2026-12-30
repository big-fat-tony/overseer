//! What there is to see at a moment, by the moment alone: a jump shows what playing shows, at any speed.
use crate::format::{self, Why};
use crate::Track;
use std::rc::Rc;

/// So much of the way before is shown with it, in steps of this.
pub const TRAIL_MS: u32 = 600;
const STEP_MS: u32 = 30;

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// Where the mouse is and was, now first: parts of the width and height of the game's picture.
    At(Vec<[f64; 2]>),
    /// Why there is none, in a few words.
    Not(&'static str),
}

/// What was handed over for a game.
pub enum Saved {
    Whole(Rc<Track>),
    /// Damaged, cut off, or of a newer Overseer.
    Not(&'static str),
}
impl Saved {
    /// None: nothing was saved for this game.
    pub fn read(file: &[u8]) -> Option<Saved> {
        let newer = file.starts_with(format::MAGIC) && file.get(format::MAGIC.len()).is_some_and(|v| *v > format::VERSION);
        (!file.is_empty()).then(|| match Track::read(file) {
            Ok(t) => Saved::Whole(t.into()),
            Err(_) if newer => Saved::Not("Saved by a newer Overseer: it can't be read here"),
            Err(_) => Saved::Not("The file is damaged: it can't be read"),
        })
    }
    /// Width over height of the game's picture.
    pub fn shape(&self) -> f64 {
        let shape = if let Saved::Whole(t) = self { t.shape() } else { None };
        shape.unwrap_or(16. / 9.).clamp(1., 4.)
    }
    pub fn at(&self, game_ms: u32) -> Shown {
        match self {
            Saved::Whole(t) => shown(t, game_ms),
            Saved::Not(why) => Shown::Not(why),
        }
    }
}

fn shown(track: &Track, game_ms: u32) -> Shown {
    let now = match track.at(game_ms) {
        Ok(s) => s,
        Err(why) => return Shown::Not(words(why)),
    };
    let before = (1..=TRAIL_MS / STEP_MS).map_while(|i| track.at(game_ms.checked_sub(i * STEP_MS)?).ok());
    let all = std::iter::once(now).chain(before.take_while(|s| (s.window.w, s.window.h) == (now.window.w, now.window.h)));
    // (the middle of the pixel)
    let part = |v: f32, size: u32| ((f64::from(v) + 0.5) / f64::from(size.max(1))).clamp(0., 1.);
    Shown::At(all.map(|s| [part(s.x, s.window.w), part(s.y, s.window.h)]).collect())
}

fn words(why: Option<Why>) -> &'static str {
    match why {
        Some(Why::OtherWindow | Why::NoWindow | Why::Reconnect) => "Not in the game",
        Some(Why::Outside) => "Outside the game's window",
        // (the pause itself takes no time in a replay: it is the moment after it)
        Some(Why::Pause) => "Not saved: after a pause",
        Some(Why::ClockLost | Why::NotTold | Why::Stalled) | None => "Not saved here",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{block, head, Gap, Record, Sample, Setting, Tick, Window};

    const WINDOW: Window = Window { x: 0, y: 0, w: 1000, h: 500, dpi: 96 };
    /// All that a real recording has, as the recorder writes them: in ten-thousandths.
    const SETTINGS: [(Setting, i32); 10] = [
        (Setting::MinimapScale, 30_000),
        (Setting::MinimapFlipped, 0),
        (Setting::HudScale, 3_300),
        (Setting::Width, 25_600_000),
        (Setting::Height, 14_400_000),
        (Setting::WindowMode, 20_000),
        (Setting::CameraLockMode, 0),
        (Setting::CameraMode, 10_000),
        (Setting::DynamicCameraLockMode, 20_000),
        (Setting::ScrollSpeed, 5_000),
    ];
    /// The game begins 5 s after the recording. The mouse goes a pixel to the right every 100 ms, and is away from 20 s to 21 s of the game.
    fn track() -> Track {
        let game = |t: u32| t.saturating_sub(5000);
        let ticks = (1..60).map(|s| Record::Tick(Tick { t: s * 1000, game_ms: game(s * 1000), took: 4 }));
        let moves = |from: u32, to: u32| Record::Moves((from..to).step_by(20).map(|t| Sample { t, x: (t / 100) as i32, y: 250 }).collect());
        let mut all = vec![Record::Run(1), Record::Settings(SETTINGS.to_vec()), Record::Window(0, WINDOW)];
        all.extend(ticks);
        all.extend([moves(6000, 25_000), moves(26_000, 59_000), Record::Gap(Gap { from: 25_000, to: 26_000, why: Why::OtherWindow })]);
        Track::read(&[head(), block(&all)].concat()).unwrap()
    }
    #[test]
    fn the_games_own_settings_are_those_of_the_last_run_that_has_them() {
        let run = |at: u64, all: &[(Setting, i32)]| [Record::Run(at), Record::Settings(all.to_vec())];
        let all = [run(1, &[(Setting::MinimapScale, 10_000), (Setting::MinimapFlipped, 0)]), run(2, &[(Setting::MinimapScale, 30_000)])].concat();
        let t = Track::read(&[head(), block(&all)].concat()).unwrap();
        let has = [Setting::MinimapScale, Setting::MinimapFlipped, Setting::HudScale].map(|s| t.setting(s));
        assert_eq!(has, [Some(30_000), Some(0), None]);
    }
    #[test]
    fn the_height_of_the_screen_is_in_pixels() {
        // (while the mouse is away only the settings say it)
        assert_eq!([10_000, 20_500].map(|t| track().screen_height(t)), [500., 1440.]);
        let of = |h: i32| Track::read(&[head(), block(&[Record::Run(1), Record::Settings(vec![(Setting::Height, h)])])].concat()).unwrap().screen_height(0);
        assert_eq!([21_600_000, 14_400_000, 0, 1440, -1, i32::MAX].map(of), [2160., 1440., 1080., 1080., 1080., 1080.]);
    }
    #[test]
    fn the_place_comes_with_the_way_to_it() {
        let Shown::At(way) = shown(&track(), 10_000) else { panic!() };
        assert_eq!(way.len(), 21);
        assert!((way[0][0] - 0.1505).abs() < 0.001 && (way[0][1] - 0.501).abs() < 1e-6, "{:?}", way[0]);
        assert!((way[0][0] - way[20][0] - 0.006).abs() < 0.001 && way.windows(2).all(|w| w[1][0] <= w[0][0]));
    }
    #[test]
    fn a_gap_ends_the_way_and_says_why() {
        let t = track();
        assert_eq!([20_500, 58_000].map(|at| shown(&t, at)), ["Not in the game", "Not saved here"].map(Shown::Not));
        let Shown::At(way) = shown(&t, 21_100) else { panic!() };
        assert_eq!(way.len(), 4, "only from after the gap");
    }
    /// The file the recorder's own test writes (`cursor/tests.rs`): the game begins 5 s in and stands still at 15 s for ten seconds.
    #[test]
    fn what_the_recorder_writes_is_read_here() {
        let file = include_bytes!("../contract/minute.mouse");
        let mouse = Saved::read(file).unwrap();
        assert_eq!(mouse.shape(), 16. / 9.);
        // (missing: up to two seconds at the start and after the pause)
        // the recorder's rhombus, at the local time of this game time; a tenth of a second is 90 pixels across
        let side = |t: i32| (t % 4000 - 2000).abs() - 1000;
        for g in (0..45_000).step_by(100).filter(|g| *g != 15_000) {
            let t = if g < 15_000 { g + 5000 } else { g + 15_000 };
            match mouse.at(g as u32) {
                Shown::At(way) => {
                    let off = (way[0][0] * 2560. - f64::from(1280 + side(t) * 9 / 10)).abs();
                    assert!(off < 92., "{off} at {g}");
                }
                Shown::Not(why) => {
                    assert!(
                        matches!(
                            (g, why),
                            (0..=2_100, "Not saved here") | (15_000..=18_100, _) | (29_900..=31_100, "Outside the game's window") | (44_000.., _)
                        ),
                        "{why} at {g}"
                    )
                }
            }
        }
        assert_eq!(mouse.at(17_500), Shown::Not("Not in the game"));
        assert_eq!(mouse.at(30_500), Shown::Not("Outside the game's window"));
    }
    #[test]
    fn one_that_cannot_be_read_is_one_line() {
        let file = include_bytes!("../contract/minute.mouse");
        let line = |f: &[u8]| match Saved::read(f).map(|s| s.at(10_000)) {
            Some(Shown::Not(why)) => why,
            other => panic!("{other:?}"),
        };
        let mut newer = file.to_vec();
        newer[8] += 1;
        assert!(line(&newer).contains("newer"));
        let mut hurt = file.to_vec();
        hurt[file.len() / 2] ^= 4;
        for f in [&hurt[..], &file[..file.len() - 1], &file[..5], b"something else"] {
            assert!(line(f).contains("damaged"));
        }
        assert!(Saved::read(&[]).is_none(), "no file: nothing is said");
    }
    #[test]
    fn a_jump_shows_what_playing_shows() {
        let t = track();
        let played: Vec<_> = (0..500).map(|i| shown(&t, i * 100)).collect();
        assert!((0..500).rev().all(|i| shown(&t, i * 100) == played[i as usize]));
    }
}
