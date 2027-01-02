//! A map that comes in steps ends up as the same picture as one that comes at once, and models can go. Without a graphics card this says nothing.
use ovr_own::figures;
use ovr_render::{Options, Renderer, Target, eye};
use ovr_scene::land::split;
use ovr_scene::stage::{Actor, Stage};
use ovr_scene::*;

fn field() -> Terrain {
    let (size, side) = (2000f32, 512usize);
    let mut vertices = vec![];
    for (x, z) in [(0., 0.), (size, 0.), (size, size), (0., size)] {
        [x, 0f32, z].iter().for_each(|v| vertices.extend(v.to_le_bytes()));
        vertices.extend([0, 127, 0, 0, 255, 255, 255, 255]);
        [x / size, z / size].iter().for_each(|v| vertices.extend(v.to_le_bytes()));
    }
    // each level of another colour, with stripes
    let levels = side.ilog2() + 1;
    let data = (0..levels).flat_map(|l| (0..(side >> l).pow(2)).flat_map(move |i| [(l * 25) as u8, if i / 8 % 2 == 0 { 200 } else { 60 }, 90, 255])).collect();
    Terrain {
        vertices,
        indices: [0u32, 2, 1, 0, 3, 2].iter().flat_map(|i| i.to_le_bytes()).collect(),
        materials: vec![Material { texture: Some(0), two_sided: true, ..Default::default() }],
        textures: vec![Texture { width: side as u32, height: side as u32, pixels: Pixels::Rgba8, levels, data }],
        pieces: vec![Piece { material: 0, baked: None, first: 0, count: 6, low: [0.; 3], high: [size, 1., size], layers: 255 }],
        ground: Ground { low: [0.; 2], cell: size, width: 2, height: 2, heights: vec![0.; 4], cells: vec![] },
        ..Default::default()
    }
}
fn shot(r: &mut Renderer, stage: &Stage) -> Vec<u8> {
    let e = eye::usual([1000., 0., 1000.]);
    (0..4).for_each(|_| r.draw(stage, &e));
    assert_eq!((r.error(), r.stats().waiting), (None, 0));
    r.picture().unwrap()
}

#[test]
fn in_steps_as_at_once() {
    let new = || pollster::block_on(Renderer::new(Target::Memory, (640, 360), Options::default()));
    let Ok(mut r) = new() else { return eprintln!("no graphics card here") };
    r.set_terrain(field());
    let whole = shot(&mut r, &Stage::default());
    assert!(r.lacking([0.; 2]).is_empty());

    let (land, finer) = split(field(), 64);
    let mut r = new().unwrap();
    r.set_land(land);
    assert_ne!(shot(&mut r, &Stage::default()), whole, "the finer levels are not there yet");
    assert_eq!(r.lacking([-300., 1000.]), [(0, 300.)]);
    finer.into_iter().for_each(|(n, t)| r.add_finer(n, t));
    assert!(r.lacking([0.; 2]).is_empty());
    assert!(shot(&mut r, &Stage::default()) == whole, "another picture");
    r.add_finer(0, Texture { width: 4, height: 4, pixels: Pixels::Rgba8, levels: 1, data: vec![0; 64] });
    r.add_finer(9, Texture { width: 4, height: 4, pixels: Pixels::Rgba8, levels: 1, data: vec![0; 64] });
    assert!(shot(&mut r, &Stage::default()) == whole, "nobody asked for these");
}
#[test]
fn models_that_go_leave_the_others() {
    let Ok(mut r) = pollster::block_on(Renderer::new(Target::Memory, (640, 360), Options::default())) else { return };
    r.set_terrain(field());
    let names = ["own/mage_blue", "own/tank_red", "own/support_blue"];
    let one = |n: &str| Stage {
        actors: vec![Actor { model: n.into(), at: [1000.; 2], scale: 1., alpha: 1., tint: [1.; 3], ..Default::default() }],
        ..Default::default()
    };
    names.iter().for_each(|n| r.add_model(n, figures::model(n).unwrap()));
    let (nobody, last, all) = (shot(&mut r, &Stage::default()), shot(&mut r, &one(names[2])), r.stats().memory);
    assert!(nobody != last);
    r.keep_models(|n| n != names[0]);
    assert!(shot(&mut r, &one(names[2])) == last && shot(&mut r, &one(names[0])) == nobody);
    assert!(r.stats().memory < all && r.models().count() == 2);
    r.add_model(names[0], figures::model(names[0]).unwrap());
    assert!(shot(&mut r, &one(names[0])) != nobody && shot(&mut r, &one(names[2])) == last && r.stats().memory == all);
}
/// The west of the field is dark: there an area of the other team leaves the picture as it is, outline and look alike.
#[test]
fn what_is_marked_ends_at_the_light() {
    use ovr_scene::effects::{Effect, Effects, Emitter, Form, Played, SIDE, Sheet, Sheets, Value};
    use ovr_scene::stage::{Drawn, Shape};
    let Ok(mut r) = pollster::block_on(Renderer::new(Target::Memory, (640, 360), Options::default())) else { return eprintln!("no graphics card here") };
    r.set_terrain(field());
    // (the light covers twice the field)
    let row = [0, 0, 255, 255, 255, 255, 255, 255];
    r.set_vision(Some(&row.repeat(8)), None, None);
    // (blocks of 4 by 4 pixels: all white, nothing see-through)
    let levels = SIDE.ilog2() - 1;
    let block = [255, 255, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0];
    let data: Vec<u8> = (0..levels).flat_map(|l| block.repeat(((SIDE >> l) / 4).pow(2) as usize)).collect();
    r.add_effect_pictures(Sheets { all: vec![Sheet { id: 1, picture: Texture { width: SIDE, height: SIDE, pixels: Pixels::Bc3, levels, data } }], ..Default::default() });
    let e = Emitter { form: Form::Face, burst: true, rate: Value::still(&[1.]), life: Value::still(&[9.]), lasts: 9., size: Value::still(&[600.; 3]), ..Default::default() };
    r.add_effects("x", Effects { pictures: vec![1], effects: vec![Effect { emitters: vec![e], lasts: 9., fades: 0., faint: false }], ..Default::default() });
    let shape = |lit| {
        let round = Shape::Disc { at: [1000., 1000.], radius: 500., inner: 0., turn: 0., angle: std::f32::consts::PI };
        Stage { shapes: vec![Drawn { shape: round, colour: [1., 0., 0., 0.8], glows: false, lit }], ..Default::default() }
    };
    let bolts = |lit| {
        let bolt = |x| Drawn { shape: Shape::Bolt { at: [x, 60., 1000.], tail: [x, 60., 900.], radius: 60. }, colour: [1., 0., 0., 0.9], glows: true, lit };
        Stage { shapes: vec![bolt(600.), bolt(1400.)], ..Default::default() }
    };
    let look = |lit| {
        let at = [1000., 60., 1000.];
        let p = Played { file: "x".into(), effect: 0, seed: 1, age: 1., over: None, from: at, at, ahead: [0., 1.], pull: 0., flies: false, tied: at, strength: 1., mine: false, scale: 1., wide: 0., lit, of: None, worn: None, bone: 0, up: 0. };
        Stage { effects: vec![p], ..Default::default() }
    };
    let bare = shot(&mut r, &Stage::default());
    // pixels that change: well in the west, well in the east (the light is soft at its edge)
    let mut changed = |s: &Stage| {
        let now = shot(&mut r, s);
        let of = |range: std::ops::Range<usize>| (0..360 * 640).filter(|i| range.contains(&(i % 640)) && now[i * 4..i * 4 + 3] != bare[i * 4..i * 4 + 3]).count();
        [of(0..230) > 0, of(410..640) > 0]
    };
    assert_eq!([changed(&shape(1.)), changed(&shape(0.))], [[false, true], [true, true]], "outline");
    assert_eq!([changed(&bolts(1.)), changed(&bolts(0.5)), changed(&bolts(0.))], [[false, true], [true, true], [true, true]], "shot");
    assert_eq!([changed(&look(1.)), changed(&look(0.5)), changed(&look(0.))], [[false, true], [true, true], [true, true]], "look");
}
/// As dark as the ground there, and the light a model stands in is its own place's.
#[test]
fn who_stands_out_of_sight_is_dark() {
    let Ok(mut r) = pollster::block_on(Renderer::new(Target::Memory, (640, 360), Options { samples: 1, shadow: 0, ..Default::default() })) else { return eprintln!("no graphics card here") };
    r.set_terrain(field());
    r.add_model("own/tank_red", figures::model("own/tank_red").unwrap());
    let seen = std::cell::Cell::new(false);
    let at = |x| Stage { actors: vec![Actor { model: "own/tank_red".into(), at: [x, 1000.], seen: seen.get(), scale: 1., alpha: 1., tint: [1.; 3], ..Default::default() }], ..Default::default() };
    // how light everything is where the picture without a light and without anybody changes when one stands there
    let mut whole = |light: Option<[u8; 64]>, x| {
        r.set_vision(None, None, None);
        let (bare, lit) = (shot(&mut r, &Stage::default()), shot(&mut r, &at(x)));
        r.set_vision(light.as_ref().map(|l| &l[..]), light.as_ref().map(|l| &l[..]), None);
        let now = shot(&mut r, &at(x));
        let own: Vec<usize> = (0..bare.len()).filter(|i| i % 4 == 0 && lit[*i..*i + 3] != bare[*i..*i + 3]).collect();
        assert!(own.len() > 200, "nobody there");
        let red = |p: &[u8]| own.iter().map(|i| p[*i] as f64).sum::<f64>() / own.len() as f64;
        (red(&lit), red(&now))
    };
    let (lit, dark) = whole(Some([0; 64]), 1000.);
    assert!((dark - (lit * 0.35 + 0.009 * 255.)).abs() < 2., "{lit} {dark}");
    let (lit, same) = whole(Some([255; 64]), 1000.);
    assert!((lit - same).abs() < 0.01);
    // (dark in the west)
    let half: [u8; 64] = std::array::from_fn(|i| if i % 8 < 2 { 0 } else { 255 });
    let [(a, west), (b, east)] = [600., 1400.].map(|x| whole(Some(half), x));
    assert!(west < a * 0.6 && (east - b).abs() < 1., "{a} {west} {b} {east}");
    seen.set(true);
    let (lit, still) = whole(Some([0; 64]), 1000.);
    assert!((lit - still).abs() < 2., "seen, but dark: {lit} {still}");
}
