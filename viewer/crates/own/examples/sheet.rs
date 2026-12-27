//! All figures in rows on a plain field, as a picture: `sheet OUT.png [people|beasts|things|moves:NAME] [SECONDS]`.
use ovr_own::figures;
use ovr_render::{eye, Options, Renderer, Target};
use ovr_scene::stage::{Act, Actor, Stage};
use ovr_scene::*;

fn field(size: f32) -> Terrain {
    let mut vertices = vec![];
    for (x, z) in [(0., 0.), (size, 0.), (size, size), (0., size)] {
        [x, 0f32, z].iter().for_each(|v| vertices.extend(v.to_le_bytes()));
        vertices.extend([0, 127, 0, 0, 255, 255, 255, 255]);
        [x, z].iter().for_each(|v| vertices.extend(v.to_le_bytes()));
    }
    Terrain {
        vertices,
        indices: [0u32, 2, 1, 0, 3, 2].iter().flat_map(|i| i.to_le_bytes()).collect(),
        materials: vec![Material { tint: [0.36, 0.46, 0.33, 1.], two_sided: true, ..Default::default() }],
        pieces: vec![Piece { material: 0, baked: None, first: 0, count: 6, low: [0.; 3], high: [size, 1., size], layers: 255 }],
        light: Light {
            sun: [0.7, 0.66, 0.58],
            direction: [0.45, -0.75, 0.35],
            sky: [0.62, 0.66, 0.74],
            horizon: [0.5; 3],
            below: [0.34; 3],
            ..Default::default()
        },
        ground: Ground { low: [0.; 2], cell: size, width: 2, height: 2, heights: vec![0.; 4], cells: vec![] },
        ..Default::default()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let what = a.get(1).map_or("people", String::as_str);
    let seconds: f32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0.4);
    let mut r = pollster::block_on(Renderer::new(Target::Memory, (1920, 1080), Options::default())).unwrap();
    r.set_terrain(field(8000.));
    let mut stage = Stage { seconds, ..Default::default() };
    let mut put = |model: String, x: f32, z: f32, turn: f32, clip: &str, t: f32| {
        let now = Act { clips: vec![name_hash(clip)], t, last: None, loops: clip == "Idle1" || clip == "Run", under: None };
        let id = stage.actors.len() as u32;
        stage.actors.push(Actor {
            id,
            model,
            at: [4000. + x, 4000. + z],
            turn: turn.to_radians(),
            scale: 1.,
            now,
            alpha: 1.,
            tint: [1.; 3],
            ..Default::default()
        });
    };
    let mut distance = 1500.;
    let classes = ["marksman", "mage", "assassin", "fighter", "tank", "support"];
    let own = |k: &str, side: &str| format!("own/{k}_{side}");
    match what {
        "people" => {
            for (i, c) in classes.iter().enumerate() {
                let x = i as f32 * 210. - 525.;
                put(own(c, "blue"), x, 260., 180., "Idle1", seconds);
                put(own(c, "red"), x, 20., 125., "Run", seconds);
                put(own(c, "blue"), x, -210., 235., "Attack1", 0.3);
            }
            for (i, c) in ["melee", "ranged", "siege", "super"].iter().enumerate() {
                put(own(&format!("minion_{c}"), "blue"), i as f32 * 150. - 540., -420., 180., "Idle1", seconds);
                put(own(&format!("minion_{c}"), "red"), i as f32 * 150. + 90., -420., 140., "Run", seconds);
            }
        }
        "beasts" => {
            distance = 2300.;
            for (i, c) in ["sentinel", "ember", "toad", "krug", "wolf", "bird", "crab", "grub"].iter().enumerate() {
                let x = i as f32 * 240. - 840.;
                put(format!("own/{c}"), x, -100., 180., "Idle1", seconds);
                put(format!("own/{c}"), x, -400., 130., "Run", seconds);
            }
            for (i, c) in ["krug_small", "wolf_small", "bird_small"].iter().enumerate() {
                put(format!("own/{c}"), i as f32 * 160. - 160., -620., 180., "Attack1", 0.3);
            }
            put("own/worm".into(), -900., 480., 170., "Idle1", seconds);
            put("own/herald".into(), -440., 420., 180., "Idle1", seconds);
            for (i, c) in ["air", "fire", "water"].iter().enumerate() {
                put(format!("own/dragon_{c}"), i as f32 * 500. + 50., 450., 200., "Idle1", seconds + i as f32 * 0.3);
            }
        }
        "things" => {
            distance = 2600.;
            for (i, s) in ["blue", "red"].iter().enumerate() {
                let x = i as f32 * 1300. - 650.;
                put(own("turret", s), x - 380., 250., 180., "Idle1", seconds);
                put(own("inhibitor", s), x - 60., 250., 180., "Idle1", seconds);
                put(own("nexus", s), x + 330., 400., 180., "Idle1", seconds);
                for (j, c) in ["ward", "controlward", "farward", "trap", "sentry", "spirit"].iter().enumerate() {
                    put(own(c, s), x + j as f32 * 110. - 330., -300., 180., "Idle1", seconds);
                }
                put(own("turret", s), x - 300., -80., 180., "Death", 1.6);
            }
            for (i, c) in ["health", "satchel", "vision"].iter().enumerate() {
                put(format!("own/plant_{c}"), i as f32 * 140. - 140., -520., 180., "Idle1", seconds);
            }
        }
        _ => {
            let name = what.trim_start_matches("moves:");
            let clips =
                "Idle1 Run Run Attack1 Attack1 Attack2 Attack2 Crit Crit Spell1 Spell1 Spell2 Spell3 Spell4 Dash Stunned Knockup Death Death Recall Respawn";
            let mut last = "";
            for (i, c) in clips.split_whitespace().enumerate() {
                let t = if last == c { 0.3 } else { 0.17 };
                last = c;
                let t = match c {
                    "Idle1" => 0.,
                    "Death" => t * 5. - 0.45,
                    "Recall" => 2.,
                    "Spell2" | "Spell3" | "Spell4" => 0.34,
                    _ => t,
                };
                put(name.into(), (i % 7) as f32 * 215. - 645., 260. - (i / 7) as f32 * 260., 145., c, t);
            }
        }
    }
    let mut names: Vec<String> = stage.actors.iter().map(|a| a.model.clone()).collect();
    names.sort();
    names.dedup();
    for n in &names {
        let m = figures::model(n).unwrap_or_else(|| panic!("no {n}"));
        println!("{n}: {} triangles", m.indices.len() / 6);
        r.add_model(n, m);
    }
    r.load_some(usize::MAX >> 1);
    let mut e = eye::usual([4000., 40., 3950.]);
    e.distance = distance;
    r.draw(&stage, &e);
    println!("{}: {:?}", r.backend(), r.stats());
    assert_eq!(r.error(), None);
    let mut p = png::Encoder::new(std::fs::File::create(&a[0]).unwrap(), 1920, 1080);
    p.set_color(png::ColorType::Rgba);
    p.write_header().unwrap().write_image_data(&r.picture().unwrap()).unwrap();
}
