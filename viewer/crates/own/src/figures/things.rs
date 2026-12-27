//! What stands: towers, inhibitors, the nexus, wards, plants, traps; and the wagon with its cannon.
use super::people::*;
use super::rig::*;
use super::shape::*;

const STONE: Colour = [158, 156, 160];
const STONE_DARK: Colour = [98, 98, 110];
const STONE_LIGHT: Colour = [198, 194, 190];
const TAU: f32 = std::f32::consts::TAU;
const BODY: usize = 1;
const TOP: usize = 2;
const RUBBLE: usize = 3;
/// Too small to be seen.
const NONE: V = [0.02; 3];

/// Its bones are the root, what stands, what floats over it (joined at `top`), and what lies around once it has fallen.
fn stands(top: V, high: f32, float: f32) -> Rig {
    let mut rig = Rig::new(vec![("root", None, [0.; 3]), ("body", Some(0), [0.; 3]), ("top", Some(1), top), ("rubble", Some(0), [0.; 3])]);
    let idle = move |t: f32, f: &mut Frame| {
        f.0[RUBBLE].size = NONE;
        f.shift(TOP, [0., float * wave(t), 0.]);
        // what has three or six sides looks the same after a third of the way round
        f.turn(TOP, [0., 120. * t, 0.]);
    };
    rig.add("Idle1", 5., true, idle);
    rig.add("Run", 5., true, idle).pace = Some(330.);
    for name in ["Attack1", "Attack2", "Crit"] {
        rig.add(name, 1., false, |t, f| {
            f.0[RUBBLE].size = NONE;
            f.0[TOP].size = [1. + 0.35 * (smooth(t / 0.3) - smooth((t - 0.3) / 0.5)); 3];
            f.turn(TOP, [0., 120. * smooth(t / 0.8), 0.]);
        });
    }
    rig.add("Death", 1.6, false, |t, f| {
        let k = (t / 0.7).clamp(0., 1.).powi(2);
        f.turn(BODY, [9. * k, 0., 7. * k + 1.5 * wave(t * 8.) * (1. - k)]);
        f.shift(BODY, [0., -high * 1.05 * k, 0.]);
        f.0[TOP].size = [(1. - 1.4 * k).max(0.02); 3];
        if k >= 1. {
            f.0[BODY].size = NONE;
        }
        f.0[RUBBLE].size = [smooth((t - 0.25) / 0.4).max(0.02); 3];
    });
    rig.add("Spawn", 0.7, false, |t, f| {
        f.0[RUBBLE].size = NONE;
        f.0[BODY].size = [smooth(t / 0.8).max(0.05); 3];
    });
    rig
}
fn rubble(s: &mut Shape, wide: f32, main: Colour) {
    s.on(RUBBLE);
    for i in 0..11u32 {
        let (a, r) = (i as f32 * 2.4, wide * (0.25 + 0.075 * i as f32));
        let q = wide * (0.32 - 0.017 * i as f32);
        s.ball([r * a.sin(), q * 0.45, r * a.cos()], [q, q * 0.8, q], 6, 0.5, i * 7 + 1, [STONE, STONE_DARK, STONE, main][i as usize % 4]);
    }
}
/// `n` times around the upright axis.
fn around(s: &mut Shape, n: u32, from: f32, one: impl Fn(&mut Shape)) {
    for i in 0..n {
        s.placed([0.; 3], [0., from + i as f32 * 360. / n as f32, 0.], &one);
    }
}

pub fn turret(red: bool) -> Figure {
    let [main, deep, light, shine] = team(red);
    let mut s = Shape::default();
    s.on(BODY).stack([0.; 3], 8, &[(-20., 118., 118., 0.), (22., 112., 112., 0.), (34., 96., 96., 0.)], STONE_DARK);
    s.stack([0.; 3], 8, &[(32., 84., 84., 0.), (70., 72., 72., 0.), (250., 52., 52., 0.), (330., 56., 56., 0.)], STONE);
    s.stack([0.; 3], 8, &[(118., 71., 71., 0.), (142., 69., 69., 0.)], main);
    s.stack([0.; 3], 8, &[(326., 58., 58., 0.), (352., 86., 86., 0.), (374., 88., 88., 0.)], STONE_DARK);
    // battlements, banners, buttresses
    around(&mut s, 8, 22.5, |s| s.block([0., 388., 80.], [17., 17., 11.], 0.85, STONE_LIGHT));
    around(&mut s, 4, 0., |s| {
        s.plate(&[[-21., 336., 60.], [21., 336., 60.], [21., 206., 62.], [0., 178., 66.], [-21., 206., 62.]], [0., 0., 5.], main);
        s.plate(&[[-10., 306., 64.], [0., 322., 64.], [10., 306., 64.], [0., 272., 65.]], [0., 0., 6.], light);
    });
    around(&mut s, 4, 45., |s| s.tube(5, &[([0., 0., 110.], 24.), ([0., 100., 88.], 17.), ([0., 190., 63.], 5.)], STONE_LIGHT));
    // three claws that hold the crystal
    around(&mut s, 3, 60., |s| s.tube(5, &[([0., 372., 52.], 13.), ([0., 430., 72.], 11.), ([0., 492., 62.], 7.), ([0., 528., 36.], 1.5)], deep));
    s.on(TOP).gem([0., 448., 0.], 38., 66., 56., 6, shine);
    rubble(&mut s, 120., deep);
    Figure { rig: stands([0., 448., 0.], 560., 7.), shape: s, scale: 1., size: [110., 530., 200.] }
}
pub fn inhibitor(red: bool) -> Figure {
    let [main, deep, _, shine] = team(red);
    let mut s = Shape::default();
    s.on(BODY).stack([0.; 3], 10, &[(-12., 148., 148., 0.), (14., 142., 142., 0.), (24., 122., 122., 0.)], STONE_DARK);
    s.stack([0.; 3], 10, &[(22., 104., 104., 0.), (36., 98., 98., 0.)], main);
    s.stack([0.; 3], 10, &[(34., 80., 80., 0.), (46., 66., 66., 0.)], STONE);
    around(&mut s, 5, 36., |s| {
        s.tube(5, &[([0., 10., 124.], 24.), ([0., 90., 132.], 17.), ([0., 158., 106.], 10.), ([0., 196., 74.], 1.5)], STONE_LIGHT);
        s.tube(5, &[([0., 74., 131.], 20.5), ([0., 94., 132.], 18.5)], deep);
    });
    s.on(TOP).gem([0., 142., 0.], 52., 92., 78., 6, shine);
    rubble(&mut s, 130., deep);
    Figure { rig: stands([0., 142., 0.], 260., 9.), shape: s, scale: 1., size: [150., 240., 130.] }
}
pub fn nexus(red: bool) -> Figure {
    let [main, deep, light, shine] = team(red);
    let mut s = Shape::default();
    s.on(BODY).stack([0.; 3], 12, &[(-14., 300., 300., 0.), (18., 290., 290., 0.), (30., 262., 262., 0.)], STONE_DARK);
    s.stack([0.; 3], 12, &[(28., 236., 236., 0.), (54., 222., 222., 0.)], STONE);
    s.stack([0.; 3], 12, &[(52., 190., 190., 0.), (74., 170., 170., 0.)], main);
    s.stack([0.; 3], 12, &[(72., 138., 138., 0.), (98., 104., 104., 0.)], STONE_LIGHT);
    around(&mut s, 6, 0., |s| {
        s.tube(6, &[([0., 20., 246.], 38.), ([0., 150., 252.], 27.), ([0., 268., 200.], 16.), ([0., 344., 128.], 2.)], STONE_LIGHT);
        s.tube(6, &[([0., 118., 252.], 34.), ([0., 152., 252.], 30.)], deep);
        s.gem([0., 176., 278.], 12., 24., 24., 5, light);
    });
    s.on(TOP).gem([0., 268., 0.], 106., 196., 160., 6, shine);
    around(&mut s, 3, 0., |s| s.gem([0., 262., 150.], 16., 34., 26., 5, light));
    around(&mut s, 3, 60., |s| s.gem([0., 288., 150.], 16., 34., 26., 5, light));
    rubble(&mut s, 250., deep);
    Figure { rig: stands([0., 268., 0.], 480., 14.), shape: s, scale: 1., size: [280., 460., 230.] }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Small {
    Ward,
    ControlWard,
    FarWard,
    Trap,
}
pub fn small(kind: Small, red: bool) -> Figure {
    let [main, deep, light, _] = team(red);
    let mut s = Shape::default();
    let glow: Colour = match kind {
        Small::Ward => [255, 224, 104],
        Small::ControlWard => [255, 104, 200],
        Small::FarWard => [120, 220, 255],
        Small::Trap => light,
    };
    s.on(BODY).stack([0.; 3], 8, &[(0., 25., 25., 0.), (7., 22., 22., 0.), (10., 14., 14., 0.)], main);
    if kind == Small::Trap {
        around(&mut s, 6, 0., |s| s.tube(4, &[([0., 4., 24.], 7.), ([0., 26., 34.], 1.)], deep));
    } else {
        s.tube(6, &[([0., 6., 0.], 8.), ([0., 44., 0.], 5.), ([0., 62., 0.], 7.)], WOOD);
        s.stack([0.; 3], 6, &[(26., 8.5, 8.5, 0.), (34., 8.5, 8.5, 0.)], main);
        around(&mut s, 3, 60., |s| s.tube(4, &[([0., 58., 5.], 4.5), ([0., 74., 19.], 4.), ([0., 96., 15.], 1.)], deep));
    }
    let y = if kind == Small::Trap { 18. } else { 82. };
    s.on(TOP).ball([0., y, 0.], [13., if kind == Small::FarWard { 18. } else { 13. }, 13.], if kind == Small::ControlWard { 9 } else { 6 }, 0., 0, glow);
    rubble(&mut s, 14., deep);
    Figure { rig: stands([0., y, 0.], 100., 2.5), shape: s, scale: 1., size: [28., 100., 45.] }
}
/// The fruits of the jungle: `pod` is their colour.
pub fn plant(pod: Colour) -> Figure {
    let (leaf, dark) = ([92, 148, 84], [52, 98, 68]);
    let mut s = Shape::default();
    s.on(BODY);
    for (n, from, c) in [(4, 0., leaf), (4, 45., dark)] {
        around(&mut s, n, from, |s| s.plate(&[[0., 4., 6.], [-13., 20., 30.], [0., 13., 56.], [13., 20., 30.]], [0., 4., 0.], c));
    }
    s.tube(5, &[([0., 0., 0.], 9.), ([0., 34., 0.], 6.)], dark);
    s.on(TOP).ball([0., 48., 0.], [23., 24., 23.], 9, 0.08, 4, pod);
    s.stack([0.; 3], 5, &[(66., 9., 9., 0.), (76., 3., 3., 3.)], leaf);
    rubble(&mut s, 12., pod);
    Figure { rig: stands([0., 48., 0.], 80., 1.5), shape: s, scale: 1., size: [40., 76., 55.] }
}

/// Rocks somebody put in the way.
pub fn rock(red: bool) -> Figure {
    let [main, deep, ..] = team(red);
    let mut s = Shape::default();
    s.on(BODY);
    for (i, (x, z, w, h)) in [(0., 0., 52., 170.), (-44., 14., 34., 112.), (40., -20., 36., 128.), (10., 46., 28., 84.)].into_iter().enumerate() {
        let c = [STONE, STONE_DARK, STONE_LIGHT, STONE_DARK][i];
        s.stack([x, 0., z], 6, &[(0., w, w, 0.), (h * 0.7, w * 0.8, w * 0.8, 0.), (h, w * 0.3, w * 0.3, 0.)], c);
    }
    s.stack([0.; 3], 8, &[(0., 84., 84., 0.), (9., 78., 78., 0.)], main);
    s.on(TOP).ball([0., 176., 0.], [9.; 3], 6, 0., 0, deep);
    rubble(&mut s, 40., deep);
    Figure { rig: stands([0., 176., 0.], 180., 1.), shape: s, scale: 1., size: [70., 185., 80.] }
}
/// Something that shines and floats: a sphere, a lantern, a soul.
pub fn orb(red: bool) -> Figure {
    let [main, deep, light, shine] = team(red);
    let mut s = Shape::default();
    s.on(BODY).stack([0.; 3], 8, &[(0., 34., 34., 0.), (4., 30., 30., 0.)], deep);
    s.on(TOP).ball([0., 62., 0.], [27.; 3], 9, 0., 0, light);
    around(&mut s, 3, 0., |s| s.ball([0., 62., 34.], [8.; 3], 6, 0., 0, shine));
    rubble(&mut s, 12., main);
    Figure { rig: stands([0., 62., 0.], 90., 7.), shape: s, scale: 1., size: [38., 95., 45.] }
}
/// A pole with a flag.
pub fn banner(red: bool) -> Figure {
    let [main, deep, light, _] = team(red);
    let mut s = Shape::default();
    s.on(BODY).stack([0.; 3], 8, &[(0., 24., 24., 0.), (9., 16., 16., 0.)], STONE_DARK);
    s.tube(6, &[([0., 6., 0.], 6.), ([0., 176., 0.], 4.)], WOOD);
    for z in [-3., 3.] {
        s.plate(&[[0., 168., z], [58., 158., z], [46., 128., z], [58., 98., z], [0., 104., z]], [0., 130., 0.], main);
    }
    around(&mut s, 4, 45., |s| s.tube(4, &[([0., 6., 14.], 5.), ([0., 26., 24.], 1.)], deep));
    s.on(TOP).ball([0., 184., 0.], [10.; 3], 6, 0., 0, light);
    rubble(&mut s, 16., main);
    Figure { rig: stands([0., 184., 0.], 190., 1.), shape: s, scale: 1., size: [40., 195., 60.] }
}

/// A cannon on wheels; `sentry`: on a foot that stays where it is.
pub fn cannon(red: bool, sentry: bool) -> Figure {
    const GUN: usize = 2;
    const WHEEL: f32 = 26.;
    let [main, deep, light, shine] = team(red);
    let mut s = Shape::default();
    let wheels: Vec<V> = if sentry { vec![] } else { vec![[-48., WHEEL, 38.], [48., WHEEL, 38.], [-48., WHEEL, -38.], [48., WHEEL, -38.]] };
    s.on(BODY);
    if sentry {
        around(&mut s, 3, 0., |s| s.tube(5, &[([0., 58., 6.], 13.), ([0., 26., 40.], 10.), ([0., 0., 54.], 13.)], STEEL));
        s.stack([0.; 3], 8, &[(48., 28., 28., 0.), (66., 34., 34., 0.), (76., 24., 24., 0.)], main);
    } else {
        s.block([0., 46., 0.], [40., 16., 62.], 0.9, main);
        s.block([0., 32., 0.], [43., 6., 66.], 1., STEEL);
        s.block([0., 70., -40.], [34., 12., 20.], 0.7, deep);
        for k in [-1., 1.] {
            s.plate(&[[k * 42., 64., 60.], [k * 42., 64., -24.], [k * 48., 92., -10.], [k * 48., 92., 40.]], [6., 0., 0.], main);
            s.tube(4, &[([k * 26., 46., 60.], 9.), ([k * 26., 40., 92.], 1.)], STEEL);
        }
    }
    for (i, w) in wheels.iter().enumerate() {
        let k = w[0].signum();
        s.on(3 + i).tube(10, &[(*w, WHEEL), ([w[0] + k * 14., w[1], w[2]], WHEEL)], WOOD);
        s.tube(8, &[([w[0] + k * 12., w[1], w[2]], 17.), ([w[0] + k * 18., w[1], w[2]], 15.)], STEEL);
        for j in [0., 90.] {
            s.placed([w[0] + k * 18., w[1], w[2]], [j, 0., 0.], |s| s.block([0.; 3], [2., 22., 3.5], 1., DARK));
        }
    }
    let barrel = [([0., 84., -34.], 17.), ([0., 86., -8.], 22.), ([0., 94., 36.], 15.), ([0., 98., 64.], 14.), ([0., 99., 72.], 19.), ([0., 101., 82.], 19.)];
    s.on(GUN).tube(8, &barrel, STEEL);
    s.tube(8, &[([0., 87., -6.], 24.), ([0., 90., 12.], 22.)], main);
    s.tube(6, &[([0., 100.5, 80.], 12.), ([0., 101., 84.], 12.)], shine);
    s.plate(&[[0., 100., -14.], [0., 134., -34.], [0., 96., -40.]], [6., 0., 0.], light);
    let mut bones = vec![("root", None, [0.; 3]), ("body", Some(0), [0., 40., 0.]), ("gun", Some(1), [0., 84., -10.])];
    bones.extend(wheels.iter().map(|w| ("wheel", Some(0), *w)));
    let n = wheels.len();
    let mut rig = Rig::new(bones);
    rig.add("Idle1", 2., true, |t, f| f.turn(GUN, [2. * wave(t), 0., 0.]));
    // a wheel is once round after the length of its rim
    let run = rig.add("Run", 0.5, true, |t, f| {
        (0..n).for_each(|i| f.turn(3 + i, [360. * t, 0., 0.]));
        f.shift(BODY, [0., 1.5 * wave(t), 0.]);
    });
    run.pace = Some(WHEEL * TAU / run.seconds);
    for name in ["Attack1", "Attack2", "Crit", "Spell1", "Spell2", "Spell3", "Spell4"] {
        rig.add(name, 1., false, |t, f| {
            let aims: &[(usize, V)] = &[(GUN, [-9., 0., 0.])];
            f.keys(t, &[(0., &[]), (0.2, aims), (0.3, aims), (0.36, &[(GUN, [-20., 0., 0.]), (BODY, [-5., 0., 0.])]), (0.7, &[])]);
            f.shift(GUN, [0., 0., -24. * (smooth((t - 0.29) / 0.06) - smooth((t - 0.36) / 0.4))]);
        });
    }
    rig.add("Stunned", 1., true, |t, f| f.turn(GUN, [16., 0., 3. * wave(t)]));
    rig.add("Knockup", 1., true, |t, f| f.turn(BODY, [-14., 0., 6. * wave(t)]));
    rig.add("Death", 1.2, false, |t, f| {
        let k = smooth(t / 0.4).powi(2);
        f.turn(BODY, [6. * k, 0., 11. * k]);
        f.shift(BODY, [0., -20. * k, 0.]);
        f.turn(GUN, [34. * k, 16. * k, 0.]);
        for i in 0..n {
            let s = if i % 2 == 0 { 1. } else { -1. };
            f.turn(3 + i, [0., 0., s * 82. * k]);
            f.shift(3 + i, [-s * 26. * k, -18. * k, 0.]);
        }
    });
    rig.add("Spawn", 0.7, false, |t, f| f.0[BODY].size = [smooth(t).max(0.05); 3]);
    Figure { rig, shape: s, scale: if sentry { 0.6 } else { 0.64 }, size: [65., 130., if sentry { 100. } else { 110. }] }
}
