//! Many effects at once whose pictures are not on the graphics card yet. Without one this says nothing.
use ovr_render::{eye, Options, Renderer, Target};
use ovr_scene::effects::{Effect, Effects, Emitter, Played, Sheet, Sheets, SIDE};
use ovr_scene::stage::Stage;
use ovr_scene::{Pixels, Texture};

#[test]
fn says_that_pictures_are_still_to_come() {
    let Ok(mut r) = pollster::block_on(Renderer::new(Target::Memory, (640, 360), Options::default())) else { return eprintln!("no graphics card here") };
    const MANY: u16 = 60;
    let levels = SIDE.ilog2() + 1;
    let data: Vec<u8> = (0..levels).flat_map(|l| vec![200; ((SIDE >> l) * (SIDE >> l) * 4) as usize]).collect();
    let picture = |n: u16| Sheet { id: n as u64 + 1, picture: Texture { width: SIDE, height: SIDE, pixels: Pixels::Rgba8, levels, data: data.clone() } };
    let emitters = (0..MANY).map(|n| Emitter { picture: n, burst: true, lasts: 1., ..Default::default() }).collect();
    let e = Effects { pictures: (1..=MANY as u64).collect(), effects: vec![Effect { emitters, lasts: 1., fades: 0., faint: false }], ..Default::default() };
    r.add_effect_pictures(Sheets { all: (0..MANY).map(picture).collect(), ..Default::default() });
    r.add_effects("x", e);
    let at = [1000., 50., 1000.];
    let p =
        Played { file: "x".into(), effect: 0, seed: 1, age: 0.5, over: None, from: at, at, ahead: [0., 1.], pull: 0., flies: false, tied: at, strength: 1., mine: false, scale: 1., wide: 0., lit: 0., of: None, worn: None, bone: 0, up: 0. };
    let s = Stage { effects: vec![p], ..Default::default() };
    let mut left = vec![];
    for _ in 0..4 {
        r.draw(&s, &eye::usual([1000., 0., 1000.]));
        left.push(r.stats().waiting);
    }
    assert_eq!(left, [36, 12, 0, 0]);
}
/// "a" is there; of "b" one picture has come and the other is still to come when the files of an earlier game go.
#[test]
fn a_file_that_waits_for_a_picture_keeps_those_it_has() {
    let Ok(mut r) = pollster::block_on(Renderer::new(Target::Memory, (640, 360), Options::default())) else { return eprintln!("no graphics card here") };
    let sheet = |id| Sheets {
        all: vec![Sheet { id, picture: Texture { width: 4, height: 4, pixels: Pixels::Rgba8, levels: 1, data: vec![0; 64] } }],
        ..Default::default()
    };
    let file = |pictures: &[u64]| Effects { pictures: pictures.to_vec(), ..Default::default() };
    r.add_effect_pictures(sheet(1));
    r.add_effect_pictures(sheet(2));
    r.add_effects("a", file(&[1]));
    r.keep_effects(|f| f != "a", |id| id == 2);
    r.add_effect_pictures(sheet(3));
    r.add_effects("b", file(&[2, 3]));
    r.add_effects("a", file(&[1]));
    assert_eq!((r.effects("a").is_some(), r.effects("b").is_some()), (false, true));
}
