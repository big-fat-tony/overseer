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
