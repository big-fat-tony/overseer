use std::collections::VecDeque;

use super::files;
use super::format::{self, Action, Gap, Key, Record, Sample, Tick, Why, Window};
use super::watch::{self, place, Heard, Look, World};
use ovr_mouse::{Spot, Track};

const FULL: Window = Window {
    x: 0,
    y: 0,
    w: 2560,
    h: 1440,
    dpi: 144,
};

/// A game made up of functions of the local time; nothing here waits.
struct Play<L, G> {
    now: u32,
    end: u32,
    look: L,
    /// What the game's clock says; None: no answer.
    game: G,
    /// The camera's keys that are down.
    held: fn(u32) -> Vec<Action>,
    told: VecDeque<Heard>,
}

impl<L: Fn(u32) -> Look, G: Fn(u32) -> Option<u32>> World for Play<L, G> {
    fn next(&mut self) -> u32 {
        let was = self.now;
        self.now += 16;
        if self.now / 1000 != was / 1000 {
            if let Some(game_ms) = (self.game)(self.now) {
                self.told.push_back(Heard::Tick(Tick {
                    t: self.now,
                    game_ms,
                    took: 4,
                }));
            }
        }
        if self.now >= self.end {
            self.told.push_back(Heard::Stop);
        }
        self.now
    }
    fn look(&mut self) -> Look {
        (self.look)(self.now)
    }
    fn held(&mut self) -> Vec<Action> {
        (self.held)(self.now)
    }
    fn heard(&mut self) -> Option<Heard> {
        self.told.pop_front()
    }
}

fn play(
    began: u64,
    end: u32,
    look: impl Fn(u32) -> Look,
    game: impl Fn(u32) -> Option<u32>,
) -> Vec<u8> {
    let mut world = Play {
        now: 0,
        end,
        look,
        game,
        held: |_| Vec::new(),
        told: VecDeque::from([Heard::Match(42)]),
    };
    let mut file = Vec::new();
    watch::run(&mut world, began, &mut file).unwrap();
    file
}

/// To the right, a pixel every 10 ms.
fn right(t: u32) -> Look {
    Look::Here((t / 10) as i32, 700, FULL)
}

fn gaps(file: &[u8]) -> Vec<Gap> {
    let all = format::read(file).unwrap().0;
    all.iter()
        .filter_map(|r| match r {
            Record::Gap(g) => Some(*g),
            _ => None,
        })
        .collect()
}

fn near(track: &Track, game_ms: u32, x: f32) {
    let s = track.at(game_ms).unwrap();
    assert!((s.x - x).abs() < 3., "{game_ms}: {} and not {x}", s.x);
}

#[test]
fn every_record_comes_back() {
    let all = [
        Record::Run(u64::MAX),
        Record::Match(8_000_000_000),
        Record::Window(
            7,
            Window {
                x: -1920,
                y: -3,
                ..FULL
            },
        ),
        Record::Tick(Tick {
            t: 1000,
            game_ms: u32::MAX,
            took: 3,
        }),
        Record::Moves(vec![
            Sample {
                t: 5,
                x: i32::MAX,
                y: 0,
            },
            Sample {
                t: 21,
                x: i32::MIN,
                y: -1,
            },
        ]),
        Record::Gap(Gap {
            from: 1,
            to: 2,
            why: Why::Stalled,
        }),
        Record::Settings(format::SETTINGS.map(|s| (s, i32::MAX - s as i32)).to_vec()),
        Record::Watched(9, format::ACTIONS.to_vec()),
        Record::Key(Key {
            t: u32::MAX,
            action: Action::Lock,
            down: true,
        }),
    ];
    let file = [format::head(), format::block(&all)].concat();
    assert_eq!(format::read(&file).unwrap(), (all.to_vec(), file.len()));
}

#[test]
fn a_file_cut_or_damaged_anywhere_gives_what_was_whole() {
    let one = Record::Match(1);
    let first = [format::head(), format::block(std::slice::from_ref(&one))].concat();
    let file = [first.clone(), format::block(&[Record::Match(2)])].concat();
    for cut in first.len()..file.len() {
        assert_eq!(
            format::read(&file[..cut]).unwrap(),
            (vec![one.clone()], first.len())
        );
        let mut hurt = file.clone();
        hurt[cut] ^= 4;
        assert_eq!(format::read(&hurt).unwrap().0, std::slice::from_ref(&one));
    }
    let mut newer = file;
    newer[8] += 1;
    assert!(format::read(&newer).is_err() && format::read(b"OVR").is_err());
}

#[test]
fn from_the_mouse_to_a_place_at_a_game_time() {
    // the loading screen stands at 35 s; the game begins 10 s in
    let file = play(1, 60_000, right, |t| {
        Some(t.checked_sub(10_000).unwrap_or(35_000))
    });
    let track = Track::read(&file).unwrap();
    near(&track, 5000, 1500.);
    near(&track, 40_123, 5012.);
    assert_eq!(track.at(5000).unwrap().window, FULL);
    assert_eq!(track.at(70_000), Err(None));
    // 60 looks a second for 50 s, each a few bytes
    assert!(file.len() < 60 * 50 * 5, "{}", file.len());
}

#[test]
fn a_mouse_that_lies_still_costs_nothing_and_does_not_glide() {
    let still = |t| Look::Here(if t < 20_000 { 100 } else { 900 }, 5, FULL);
    let file = play(1, 30_000, still, Some);
    let track = Track::read(&file).unwrap();
    let at = |t| track.at(t).map(|s: Spot| s.x);
    assert_eq!((at(19_900), at(20_100)), (Ok(100.), Ok(900.)));
    assert!(file.len() < 700, "{}", file.len());
}

#[test]
fn behind_another_window_there_is_only_a_gap() {
    let look = |t| match t {
        20_000..25_000 => Look::Not(Why::OtherWindow),
        25_000..26_000 => Look::Not(Why::Outside),
        _ => right(t),
    };
    let file = play(1, 40_000, look, Some);
    assert_eq!(
        gaps(&file).iter().map(|g| g.why).collect::<Vec<_>>(),
        [Why::OtherWindow, Why::Outside]
    );
    let (all, _) = format::read(&file).unwrap();
    let inside = |s: &Sample| (20_000..26_000).contains(&s.t);
    assert!(!all
        .iter()
        .any(|r| matches!(r, Record::Moves(m) if m.iter().any(inside))));
    let track = Track::read(&file).unwrap();
    assert_eq!(track.at(22_000), Err(Some(Why::OtherWindow)));
    assert_eq!(track.at(25_500), Err(Some(Why::Outside)));
    near(&track, 27_000, 2700.);
}

#[test]
fn a_pause_is_no_game_time() {
    // stands still at 20 s for half a minute
    let game = |t: u32| {
        Some(if t < 20_000 {
            t
        } else {
            t.max(50_000) - 30_000
        })
    };
    let file = play(1, 80_000, right, game);
    assert_eq!(gaps(&file).len(), 1);
    assert_eq!(gaps(&file)[0].why, Why::Pause);
    let track = Track::read(&file).unwrap();
    near(&track, 19_000, 1900.);
    near(&track, 30_000, 6000.);
}

#[test]
fn a_game_that_does_not_say_its_time_is_lost_after_a_while() {
    let game = |t| (!(20_000..40_000).contains(&t)).then_some(t);
    let file = play(1, 60_000, right, game);
    assert_eq!(gaps(&file)[0].why, Why::ClockLost);
    let track = Track::read(&file).unwrap();
    // the clock went on as before, so what was still saved counts
    near(&track, 22_000, 2200.);
    assert_eq!(track.at(35_000), Err(Some(Why::ClockLost)));
    near(&track, 45_000, 4500.);
}

#[test]
fn answers_that_come_unevenly_do_not_shake_the_time() {
    let game = |t: u32| Some(t + [0, 60, 15, 90, 30][(t / 1000 % 5) as usize]);
    let track = Track::read(&play(1, 60_000, right, game)).unwrap();
    for t in (10_000..50_000).step_by(730) {
        near(&track, t, (t - 30) as f32 / 10.);
    }
}

#[test]
fn a_computer_that_slept_leaves_a_gap() {
    struct Sleeps<W>(W, bool);
    impl<L: Fn(u32) -> Look, G: Fn(u32) -> Option<u32>> World for Sleeps<Play<L, G>> {
        fn next(&mut self) -> u32 {
            if self.0.now > 10_000 && !std::mem::replace(&mut self.1, true) {
                self.0.now += 3000;
            }
            self.0.next()
        }
        fn look(&mut self) -> Look {
            self.0.look()
        }
        fn held(&mut self) -> Vec<Action> {
            self.0.held()
        }
        fn heard(&mut self) -> Option<Heard> {
            self.0.heard()
        }
    }
    let inner = Play {
        now: 0,
        end: 20_000,
        look: right,
        game: Some,
        held: |_| Vec::new(),
        told: VecDeque::new(),
    };
    let mut file = Vec::new();
    watch::run(&mut Sleeps(inner, false), 1, &mut file).unwrap();
    assert_eq!(gaps(&file)[0].why, Why::Stalled);
    let track = Track::read(&file).unwrap();
    assert_eq!(track.at(12_000), Err(Some(Why::Stalled)));
}

#[test]
fn a_mouse_counts_only_inside_of_the_picture() {
    let window = Window { x: -2560, ..FULL };
    assert_eq!(place(-2560, 0, window), Look::Here(0, 0, window));
    assert_eq!(place(-1, 1439, window), Look::Here(2559, 1439, window));
    for (x, y) in [(0, 0), (-2561, 5), (-5, 1440)] {
        assert_eq!(place(x, y, window), Look::Not(Why::Outside));
    }
}

#[test]
fn a_full_disk_ends_it_with_an_error() {
    struct Full(usize);
    impl std::io::Write for Full {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0 = self
                .0
                .checked_sub(b.len())
                .ok_or(std::io::ErrorKind::StorageFull)?;
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut world = Play {
        now: 0,
        end: 60_000,
        look: right,
        game: Some,
        held: |_| Vec::new(),
        told: VecDeque::new(),
    };
    assert!(watch::run(&mut world, 1, &mut Full(2000)).is_err());
    assert!(world.now < 60_000);
}

#[test]
fn one_file_per_match_also_after_a_crash_and_a_reconnect() {
    let dir = std::env::temp_dir().join(format!("overseer-mouse-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // cut off in the middle of a block
    let first = play(1, 30_000, right, Some);
    let crashed = files::part(&dir, 1);
    std::fs::write(&crashed, &first[..first.len() - 5]).unwrap();
    files::keep(&crashed).unwrap();
    // back in the same match, whose clock went on
    let second = files::part(&dir, 2);
    std::fs::write(&second, play(2, 30_000, right, |t| Some(t + 60_000))).unwrap();
    // (kept twice: the second time after a crash between the two steps)
    let copy = std::fs::read(&second).unwrap();
    files::keep(&second).unwrap();
    std::fs::write(&second, copy).unwrap();
    files::keep(&second).unwrap();
    // nothing in it
    let empty = files::part(&dir, 3);
    std::fs::write(&empty, format::head()).unwrap();
    files::keep(&empty).unwrap();

    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    let track = Track::read(&files::of(&dir, 42).unwrap()).unwrap();
    assert!(
        files::of(&dir, 43).unwrap().is_empty(),
        "not saved: no trouble"
    );
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(names, ["42.mouse"]);
    near(&track, 10_000, 1000.);
    assert_eq!(track.at(50_000), Err(Some(Why::Reconnect)));
    near(&track, 80_000, 2000.);
}

/// The contract with the 3D replay, whose tests read this very file, in the form of the first
/// version that saved the mouse (without the game's settings): a minute with a pause, another
/// window in front, and a mouse that left the picture. `OVERSEER_WRITE=1` writes it anew.
#[test]
fn the_recorder_writes_what_the_replay_reads() {
    let look = |t: u32| match t {
        30_000..33_000 => Look::Not(Why::OtherWindow),
        45_000..46_000 => Look::Not(Why::Outside),
        // round a rhombus once in four seconds
        _ => {
            let side = |t: u32| ((t % 4000) as i32 - 2000).abs() - 1000;
            Look::Here(1280 + side(t) * 9 / 10, 720 + side(t + 1000) / 2, FULL)
        }
    };
    // the game begins 5 s in, and stands still at 15 s for ten seconds
    let game = |t: u32| {
        let t = t.saturating_sub(5000);
        Some(if t < 15_000 {
            t
        } else {
            t.max(25_000) - 10_000
        })
    };
    let file = play(1, 60_000, look, game);
    let at = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../viewer/crates/mouse/contract/minute.mouse"
    );
    if std::env::var_os("OVERSEER_WRITE").is_some() {
        std::fs::write(at, &file).unwrap();
    }
    assert!(std::fs::read(at).unwrap() == file, "{at} is another file");
}

#[test]
fn the_games_settings_are_saved_and_change_nothing_else() {
    let settings = vec![(format::Setting::MinimapScale, 15_000)];
    let mut world = Play {
        now: 0,
        end: 20_000,
        look: right,
        game: Some,
        held: |_| Vec::new(),
        told: VecDeque::from([Heard::Match(42), Heard::Settings(settings.clone())]),
    };
    let mut file = Vec::new();
    watch::run(&mut world, 1, &mut file).unwrap();
    let all = format::read(&file).unwrap().0;
    assert!(all.contains(&Record::Settings(settings)));
    let without: Vec<_> = all
        .into_iter()
        .filter(|r| !matches!(r, Record::Settings(_)))
        .collect();
    assert_eq!(
        without,
        format::read(&play(1, 20_000, right, Some)).unwrap().0
    );
    near(&Track::read(&file).unwrap(), 10_000, 1000.);
}

#[test]
fn the_cameras_keys_are_saved_as_what_they_do() {
    let mut world = Play {
        now: 0,
        end: 20_000,
        look: right,
        // stands still from 15 s on
        game: |t: u32| Some(t.min(15_000)),
        held: |t| match t {
            5000..5100 => vec![Action::Centre],
            // before the game stood still, until after
            14_000.. => vec![Action::Ally2],
            _ => vec![],
        },
        told: VecDeque::new(),
    };
    let mut file = Vec::new();
    watch::run(&mut world, 1, &mut file).unwrap();
    let all = format::read(&file).unwrap().0;
    let keys: Vec<_> = all
        .iter()
        .filter_map(|r| match r {
            Record::Key(k) => Some((k.t / 500, k.action, k.down)),
            _ => None,
        })
        .collect();
    let (centre, ally) = (Action::Centre, Action::Ally2);
    assert_eq!(
        keys[..3],
        [(10, centre, true), (10, centre, false), (28, ally, true)]
    );
    assert!(keys.len() == 4 && !keys[3].2 && keys[3].0 < 40, "{keys:?}");
    near(&Track::read(&file).unwrap(), 10_000, 1000.);
}
