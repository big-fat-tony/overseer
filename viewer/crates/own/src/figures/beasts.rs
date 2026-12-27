//! Monsters and pets.
use super::people::*;
use super::rig::*;
use super::shape::*;

const BODY: usize = 1;
const FACE: usize = 2;
const TAIL: usize = 3;
/// Thigh and shin of a leg: 4 + 2 * leg, the front ones first.
const THIGH: usize = 4;

/// Goes on four legs, or six, or two.
struct Beast {
    body: V,
    head: V,
    tail: V,
    /// Where each is joined to the body.
    legs: Vec<V>,
    reach: f32,
    round: f32,
    /// Which part of the round each leg is at.
    phases: &'static [f32],
    /// How far the body drives ahead in a bite.
    bite: f32,
    /// Hops with all its legs at once.
    hops: bool,
}
fn beast_rig(b: &Beast) -> Rig {
    let mut bones = vec![("root", None, [0.; 3]), ("body", Some(0), b.body), ("head", Some(1), b.head), ("tail", Some(1), b.tail)];
    for l in &b.legs {
        bones.push(("thigh", Some(1), *l));
        bones.push(("shin", Some(bones.len() as u16 - 1), [l[0], l[1] * 0.5, l[2]]));
    }
    let mut rig = Rig::new(bones);
    let n = b.legs.len();
    rig.add("Idle1", 2.6, true, |t, f| {
        f.shift(BODY, [0., -1.5 + 1.5 * wave(t), 0.]);
        f.turn(FACE, [3. * wave(t + 0.2), 6. * wave(t), 0.]);
        f.turn(TAIL, [4. * wave(t), 10. * wave(2. * t), 0.]);
    });
    let run = rig.add("Run", b.round, true, |t, f| {
        if b.hops {
            // off the ground, over it, and down again
            let up = wave((t * 0.5).clamp(0., 0.5)).max(0.).powf(0.8);
            f.shift(BODY, [0., 46. * up - 8., 0.]);
            f.turn(BODY, [-16. * wave(t + 0.25) * up, 0., 0.]);
            for i in 0..n {
                let front = i < 2;
                f.turn(THIGH + 2 * i, [if front { -34. } else { 46. } * up, 0., 0.]);
                f.turn(THIGH + 2 * i + 1, [if front { 20. } else { 26. } * up, 0., 0.]);
            }
            return;
        }
        let mut drop = 0f32;
        for i in 0..n {
            let (a, k, d) = step(t + b.phases[i], b.legs[i][1], b.reach);
            f.turn(THIGH + 2 * i, [a, 0., 0.]);
            f.turn(THIGH + 2 * i + 1, [k * 0.8, 0., 0.]);
            drop = drop.max(d);
        }
        f.shift(BODY, [0., -drop, 0.]);
        f.turn(BODY, [3. * wave(2. * t), 3. * wave(t), 0.]);
        f.turn(FACE, [-4. * wave(2. * t + 0.1), 0., 0.]);
        f.turn(TAIL, [-16. + 6. * wave(2. * t), 12. * wave(t), 0.]);
    });
    run.pace = Some(pace(b.reach, run.seconds) * if b.hops { 1.25 } else { 1. });
    for (name, side) in [("Attack1", 1.), ("Attack2", -1.), ("Crit", 0.)] {
        rig.add(name, 1., false, |t, f| {
            let back: &[(usize, V)] = &[(BODY, [-15., 0., 0.]), (FACE, [-22., 14. * side, 14. * side])];
            let hit: &[(usize, V)] = &[(BODY, [11., 0., 0.]), (FACE, [24., -12. * side, -12. * side]), (TAIL, [-24., 0., 0.])];
            f.keys(t, &[(0., &[]), (0.17, back), (0.3, hit), (0.85, &[])]);
            let hump = |long: f32| wave((t / long).clamp(0., 0.5));
            f.shift(BODY, [0., 8. * hump(0.6), b.bite * (smooth(t / 0.3) - smooth((t - 0.34) / 0.4) - 0.6 * hump(0.34))]);
            for i in 0..2 {
                f.turn(THIGH + 2 * i, [-34. * hump(0.6), 0., 0.]);
            }
        });
    }
    for name in ["Spell1", "Spell2", "Spell3", "Spell4"] {
        let back: &[(usize, V)] = &[(BODY, [-20., 0., 0.]), (FACE, [-26., 0., 0.])];
        let hit: &[(usize, V)] = &[(BODY, [8., 0., 0.]), (FACE, [16., 0., 0.])];
        rig.add(name, 1., false, |t, f| f.keys(t, &[(0., &[]), (0.2, back), (0.4, hit), (0.9, &[])]));
    }
    still(&mut rig, b.body[1], |f, k| {
        f.turn(BODY, [0., 0., 100. * k]);
        f.turn(FACE, [0., 0., 20. * k]);
        for i in 0..n {
            f.turn(THIGH + 2 * i, [-20. * k, 0., 0.]);
            f.turn(THIGH + 2 * i + 1, [40. * k, 0., 0.]);
        }
    });
    rig
}
/// Stunned, thrown, dead, come up again: the same for all that have a body and a head. `dead`: how it lies, 0-1.
fn still(rig: &mut Rig, high: f32, dead: impl Fn(&mut Frame, f32)) {
    rig.add("Stunned", 1.4, true, |t, f| {
        f.shift(BODY, [0., -high * 0.1, 0.]);
        f.turn(BODY, [0., 0., 4. * wave(t)]);
        f.turn(FACE, [14., 0., 14. * wave(t + 0.2)]);
    });
    rig.add("Knockup", 0.9, true, |t, f| f.turn(BODY, [-28. + 5. * wave(t), 0., 14. * wave(t)]));
    rig.add("Death", 1.2, false, |t, f| {
        let k = smooth(t / 0.55).powi(2);
        dead(f, k);
        f.shift(BODY, [0., -high * 0.62 * k, 0.]);
    });
    rig.add("Spawn", 0.8, false, |t, f| {
        let k = smooth(t);
        f.0[BODY].size = [k.max(0.05); 3];
        f.shift(BODY, [0., high * (k - 1.), 0.]);
    });
}
/// Eyes at both sides of the middle.
fn eyes(s: &mut Shape, at: V, size: f32, c: Colour) {
    for k in [-1., 1.] {
        s.ball([k * at[0], at[1], at[2]], [size, size, size * 0.8], 6, 0., 0, c);
    }
}

pub fn wolf() -> Figure {
    let (fur, dark, light, shine) = ([92, 104, 128], [52, 58, 78], [176, 186, 200], [140, 226, 255]);
    let b = Beast {
        body: [0., 66., 0.],
        head: [0., 84., 38.],
        tail: [0., 78., -44.],
        legs: vec![[-15., 62., 30.], [15., 62., 30.], [-15., 62., -34.], [15., 62., -34.]],
        reach: 36.,
        round: 0.4584,
        phases: &[0., 0.12, 0.55, 0.67],
        bite: 34.,
        hops: false,
    };
    let mut s = Shape::default();
    s.on(BODY).tube(8, &[([0., 72., -48.], 13.), ([0., 70., -30.], 19.), ([0., 72., 0.], 20.), ([0., 76., 26.], 27.), ([0., 82., 42.], 19.)], fur);
    // a mane
    for (z, h) in [(-22., 100.), (-4., 110.), (14., 118.), (30., 118.)] {
        for k in [-1f32, 0., 1.] {
            s.tube(4, &[([k * 13., 84. - k * k * 5., z + 6.], 9.), ([k * 25., h - k * k * 16., z - 20.], 1.)], dark);
        }
    }
    s.on(FACE).tube(7, &[([0., 84., 34.], 17.), ([0., 92., 52.], 17.), ([0., 87., 68.], 10.), ([0., 82., 88.], 6.5)], light);
    s.tube(5, &[([0., 77., 58.], 7.), ([0., 72., 82.], 3.5)], dark);
    s.ball([0., 85., 89.], [4.; 3], 5, 0., 0, dark);
    eyes(&mut s, [9., 95., 65.], 3.6, shine);
    for k in [-1., 1.] {
        s.plate(&[[k * 4., 102., 48.], [k * 16., 98., 46.], [k * 16., 124., 38.]], [0., 0., 6.], fur);
    }
    s.on(TAIL).tube(6, &[([0., 78., -42.], 7.), ([0., 84., -62.], 12.), ([0., 80., -84.], 9.), ([0., 72., -100.], 1.)], dark);
    for (i, l) in b.legs.iter().enumerate() {
        s.on(THIGH + 2 * i).tube(6, &[([l[0], 72., l[2]], 14.), ([l[0], 30., l[2]], 6.5)], fur);
        s.on(THIGH + 2 * i + 1).tube(5, &[([l[0], 34., l[2]], 6.5), ([l[0], 6., l[2]], 5.)], dark);
        s.block([l[0], 4., l[2] + 5.], [7., 4., 10.], 0.7, dark);
    }
    Figure { rig: beast_rig(&b), shape: s, scale: 1., size: [70., 120., 85.] }
}

pub fn toad() -> Figure {
    let (skin, belly, wart, eye) = ([98, 142, 84], [206, 204, 140], [150, 98, 158], [250, 206, 92]);
    let b = Beast {
        body: [0., 60., 0.],
        head: [0., 82., 44.],
        tail: [0., 60., -60.],
        legs: vec![[-48., 46., 34.], [48., 46., 34.], [-56., 50., -36.], [56., 50., -36.]],
        reach: 26.,
        round: 0.7084,
        phases: &[0.; 4],
        bite: 34.,
        hops: true,
    };
    let mut s = Shape::default();
    s.on(BODY).ball([0., 76., -8.], [66., 52., 70.], 12, 0.08, 4, skin);
    s.ball([0., 58., 12.], [58., 42., 62.], 10, 0., 0, belly);
    for (x, y, z, r) in
        [(-34., 114., -22., 13.), (12., 128., -30., 15.), (38., 110., -6., 11.), (-8., 124., 4., 10.), (26., 104., -52., 12.), (-30., 98., -56., 10.)]
    {
        s.ball([x, y, z], [r; 3], 6, 0.1, 7, wart);
    }
    s.on(FACE).stack([0., 0., 40.], 10, &[(66., 40., 28., 4.), (84., 54., 36., 6.), (100., 44., 30., 0.), (110., 20., 16., -6.)], skin);
    s.stack([0., 0., 41.], 10, &[(77., 53., 36., 5.), (81., 55., 38., 6.)], [70, 44, 60]);
    for k in [-1., 1.] {
        s.ball([k * 28., 110., 50.], [15., 15., 14.], 7, 0., 0, skin);
        s.ball([k * 30., 113., 59.], [10., 10., 8.], 7, 0., 0, eye);
        s.block([k * 31., 113., 67.], [2., 7., 1.5], 1., DARK);
    }
    for (i, l) in b.legs.iter().enumerate() {
        let (front, k) = (i < 2, if i % 2 == 0 { -1. } else { 1. });
        s.on(THIGH + 2 * i).ball(*l, if front { [17., 24., 18.] } else { [22., 30., 32.] }, 7, 0., 0, skin);
        s.on(THIGH + 2 * i + 1).tube(6, &[([l[0] + k * 4., 32., l[2]], 12.), ([l[0] + k * 6., 8., l[2] + 8.], 9.)], skin);
        for a in [-1., 0., 1.] {
            s.tube(4, &[([l[0] + k * 6., 5., l[2] + 8.], 6.), ([l[0] + k * 6. + a * 13., 3., l[2] + 32.], 3.)], belly);
        }
    }
    Figure { rig: beast_rig(&b), shape: s, scale: 1.05, size: [105., 135., 105.] }
}

/// A pile of stones with a face.
pub fn krug() -> Figure {
    let (stone, dark, moss, shine) = ([146, 138, 130], [88, 82, 84], [112, 138, 84], [255, 176, 82]);
    let b = Beast {
        body: [0., 56., 0.],
        head: [0., 82., 40.],
        tail: [0., 60., -40.],
        legs: vec![[-36., 40., 26.], [36., 40., 26.], [-32., 40., -30.], [32., 40., -30.]],
        reach: 22.,
        round: 0.6667,
        phases: &[0., 0.5, 0.5, 0.],
        bite: 30.,
        hops: false,
    };
    let mut s = Shape::default();
    s.on(BODY).ball([0., 78., -8.], [54., 48., 52.], 8, 0.35, 12, stone);
    s.ball([-26., 112., -16.], [28., 24., 28.], 7, 0.35, 3, dark);
    s.ball([26., 116., -4.], [25., 25., 25.], 7, 0.35, 8, stone);
    s.ball([0., 132., -20.], [21., 18., 21.], 6, 0.3, 6, stone);
    s.stack([24., 0., -4.], 6, &[(134., 17., 16., 0.), (141., 14., 13., 0.)], moss);
    s.stack([-26., 0., -16.], 6, &[(128., 19., 18., 0.), (135., 15., 14., 0.)], moss);
    s.on(FACE).ball([0., 78., 44.], [29., 23., 22.], 7, 0.25, 15, dark);
    eyes(&mut s, [11., 82., 65.], 5., shine);
    for (i, l) in b.legs.iter().enumerate() {
        s.on(THIGH + 2 * i).ball([l[0], 36., l[2]], [19., 18., 19.], 6, 0.3, 50 + i as u32, stone);
        s.on(THIGH + 2 * i + 1).ball([l[0], 12., l[2]], [17., 13., 19.], 6, 0.3, 60 + i as u32, dark);
    }
    Figure { rig: beast_rig(&b), shape: s, scale: 1., size: [85., 145., 100.] }
}

pub fn crab() -> Figure {
    let (shell, dark, limb, shine) = ([72, 164, 158], [38, 92, 104], [214, 142, 92], [255, 240, 190]);
    let b = Beast {
        body: [0., 46., 0.],
        head: [0., 54., 36.],
        tail: [0., 50., -30.],
        legs: vec![[-40., 34., 26.], [40., 34., 26.], [-46., 34., 0.], [46., 34., 0.], [-40., 34., -26.], [40., 34., -26.]],
        reach: 15.,
        round: 0.2917,
        phases: &[0., 0.5, 0.5, 0., 0., 0.5],
        bite: 8.,
        hops: false,
    };
    let mut s = Shape::default();
    s.on(BODY).stack([0.; 3], 10, &[(34., 36., 30., 0.), (46., 56., 46., 0.), (64., 46., 38., -2.), (78., 22., 18., -6.)], shell);
    s.stack([0.; 3], 10, &[(42., 58., 48., 0.), (48., 59., 49., 0.)], dark);
    for (x, z) in [(-26., -8.), (0., 14.), (26., -8.), (0., -28.)] {
        s.gem([x, 66., z], 8., 16., 6., 5, dark);
    }
    s.on(FACE);
    for k in [-1., 1.] {
        s.tube(4, &[([k * 11., 56., 36.], 3.), ([k * 14., 84., 44.], 3.)], limb);
        s.ball([k * 14., 88., 45.], [7.5; 3], 7, 0., 0, shine);
        s.ball([k * 14., 89., 51.], [3.; 3], 5, 0., 0, DARK);
        // claws
        s.tube(5, &[([k * 34., 46., 32.], 7.), ([k * 52., 44., 56.], 8.)], limb);
        s.tube(5, &[([k * 50., 44., 54.], 12.), ([k * 46., 46., 76.], 9.), ([k * 32., 46., 90.], 1.5)], limb);
        s.tube(4, &[([k * 40., 44., 62.], 6.), ([k * 28., 44., 82.], 1.)], dark);
    }
    for (i, l) in b.legs.iter().enumerate() {
        let k = l[0].signum();
        s.on(THIGH + 2 * i).tube(4, &[([l[0], 42., l[2]], 6.), ([l[0] + k * 24., 48., l[2] * 1.3], 5.)], limb);
        s.on(THIGH + 2 * i + 1).tube(4, &[([l[0] + k * 23., 50., l[2] * 1.3], 5.), ([l[0] + k * 40., 0., l[2] * 1.6], 1.5)], limb);
    }
    Figure { rig: beast_rig(&b), shape: s, scale: 1.05, size: [65., 95., 85.] }
}

/// A walking battering ram with one eye.
pub fn herald() -> Figure {
    let (shell, dark, light, shine) = ([110, 72, 150], [54, 40, 78], [172, 130, 206], [255, 130, 214]);
    let b = Beast {
        body: [0., 120., 0.],
        head: [0., 130., 84.],
        tail: [0., 110., -90.],
        legs: vec![[-74., 112., 52.], [74., 112., 52.], [-56., 100., -60.], [56., 100., -60.]],
        reach: 48.,
        round: 0.75,
        phases: &[0., 0.5, 0.55, 0.05],
        bite: 60.,
        hops: false,
    };
    let mut s = Shape::default();
    let trunk = [([0., 112., -100.], 26.), ([0., 122., -62.], 58.), ([0., 134., -4.], 74.), ([0., 136., 48.], 70.), ([0., 128., 78.], 44.)];
    s.on(BODY).tube(10, &trunk, dark);
    // plates over its back, the front ones the largest
    for (z, w, h) in [(46., 92., 226.), (0., 84., 220.), (-44., 66., 190.), (-82., 44., 158.)] {
        for k in [-1., 1.] {
            let edge = [[0., h, z - 14.], [k * w * 0.7, h - 26., z - 6.], [k * w, h - 86., z + 8.], [k * w * 0.62, h - 62., z + 32.], [0., h - 22., z + 38.]];
            s.plate(&edge, [0., 9., 0.], shell);
        }
        s.tube(4, &[([0., h - 10., z + 8.], 11.), ([0., h + 28., z - 28.], 1.)], light);
    }
    s.on(FACE).tube(9, &[([0., 128., 68.], 44.), ([0., 124., 104.], 38.), ([0., 118., 126.], 22.)], shell);
    s.ball([0., 126., 124.], [23., 23., 16.], 9, 0., 0, shine);
    s.ball([0., 126., 137.], [7., 13., 6.], 6, 0., 0, dark);
    for k in [-1., 1.] {
        s.tube(6, &[([k * 34., 146., 88.], 15.), ([k * 66., 160., 118.], 12.), ([k * 60., 150., 160.], 7.), ([k * 36., 140., 184.], 1.)], light);
    }
    for (i, l) in b.legs.iter().enumerate() {
        let (x, r) = (l[0] * 1.08, if i < 2 { 28. } else { 22. });
        s.on(THIGH + 2 * i).tube(7, &[([l[0], l[1] + 18., l[2]], r), ([x, l[1] * 0.48, l[2]], r * 0.7)], dark);
        s.on(THIGH + 2 * i + 1).tube(6, &[([x, l[1] * 0.54, l[2]], r * 0.75), ([x, 0., l[2] + 4.], r)], shell);
        for a in [-1., 1.] {
            s.gem([x + a * r * 0.5, 7., l[2] + r + 2.], 7., 10., 7., 5, light);
        }
    }
    Figure { rig: beast_rig(&b), shape: s, scale: 1., size: [145., 240., 190.] }
}

/// A grub: a soft body in rings that rears up.
pub fn grub() -> Figure {
    const NECK: usize = 2;
    const TOP: usize = 4;
    let (skin, dark, bone, shine) = ([140, 88, 172], [66, 42, 92], [232, 214, 196], [255, 150, 220]);
    let mut s = Shape::default();
    s.on(TAIL).tube(8, &[([0., 14., -66.], 3.), ([0., 20., -48.], 16.), ([0., 24., -26.], 22.)], skin);
    s.on(BODY).tube(9, &[([0., 24., -30.], 23.), ([0., 28., -10.], 27.), ([0., 32., 8.], 25.)], skin);
    s.on(NECK).tube(9, &[([0., 32., 2.], 25.), ([0., 48., 18.], 27.), ([0., 64., 28.], 23.)], skin);
    for (part, y, z, r) in [(TAIL, 22., -36., 21.), (BODY, 26., -16., 27.5), (NECK, 42., 12., 28.)] {
        s.on(part).tube(9, &[([0., y, z - 4.], r), ([0., y + 1.5, z + 3.], r + 1.5)], dark);
    }
    s.on(TOP).ball([0., 72., 36.], [23., 22., 24.], 9, 0., 0, dark);
    s.ball([0., 74., 52.], [12., 12., 9.], 8, 0., 0, shine);
    for k in [-1., 1.] {
        s.on(TOP).tube(4, &[([k * 14., 62., 48.], 6.), ([k * 24., 56., 66.], 4.), ([k * 10., 52., 80.], 0.8)], bone);
        s.tube(4, &[([k * 12., 88., 30.], 5.), ([k * 26., 108., 12.], 0.8)], bone);
        for (part, y, z) in [(BODY, 12., -14.), (BODY, 14., 4.), (TAIL, 10., -40.)] {
            s.on(part).tube(4, &[([k * 18., y, z], 5.), ([k * 32., 0., z + 4.], 1.)], dark);
        }
    }
    let mut rig = Rig::new(vec![
        ("root", None, [0.; 3]),
        ("body", Some(0), [0., 26., 0.]),
        ("neck", Some(1), [0., 34., 4.]),
        ("tail", Some(1), [0., 24., -28.]),
        ("head", Some(2), [0., 64., 28.]),
    ]);
    rig.add("Idle1", 2., true, |t, f| {
        f.turn(NECK, [6. * wave(t), 8. * wave(t + 0.25), 0.]);
        f.turn(TOP, [-5. * wave(t), 0., 0.]);
        f.turn(TAIL, [3. * wave(t), 0., 0.]);
    });
    let run = rig.add("Run", 0.5, true, |t, f| {
        let k = wave(t);
        f.0[BODY].size = [1. - 0.06 * k, 1. + 0.12 * k, 1. - 0.13 * k];
        f.shift(BODY, [0., 5. * k + 4., 0.]);
        f.turn(NECK, [10. * k, 0., 0.]);
        f.turn(TAIL, [-14. * k, 0., 0.]);
    });
    run.pace = Some(260.);
    for (name, a) in [("Attack1", 1.), ("Attack2", -1.), ("Crit", 0.), ("Spell1", 0.), ("Spell2", 0.), ("Spell3", 0.), ("Spell4", 0.)] {
        rig.add(name, 1., false, |t, f| {
            let back: &[(usize, V)] = &[(NECK, [-34., 12. * a, 0.]), (TOP, [-16., 0., 0.])];
            let hit: &[(usize, V)] = &[(NECK, [40., -10. * a, 0.]), (TOP, [12., 0., 0.])];
            f.keys(t, &[(0., &[]), (0.17, back), (0.3, hit), (0.8, &[])])
        });
    }
    still(&mut rig, 26., |f, k| {
        f.turn(BODY, [0., 0., 110. * k]);
        f.turn(TOP, [30. * k, 0., 0.]);
        f.turn(NECK, [30. * k, 0., 0.]);
    });
    Figure { rig, shape: s, scale: 1., size: [60., 100., 75.] }
}

/// A round bird on two legs with a large beak.
pub fn bird() -> Figure {
    let (plume, dark, beak, crest) = ([186, 74, 66], [96, 40, 52], [240, 186, 88], [250, 134, 74]);
    let b = Beast {
        body: [0., 64., 0.],
        head: [0., 92., 26.],
        tail: [0., 70., -36.],
        legs: vec![[-15., 46., -2.], [15., 46., -2.]],
        reach: 28.,
        round: 0.4167,
        phases: &[0., 0.5],
        bite: 30.,
        hops: false,
    };
    let mut s = Shape::default();
    s.on(BODY).tube(9, &[([0., 76., -44.], 9.), ([0., 72., -22.], 27.), ([0., 76., 6.], 31.), ([0., 90., 26.], 21.)], plume);
    s.ball([0., 66., 12.], [22., 20., 22.], 8, 0., 0, [236, 206, 170]);
    for k in [-1., 1.] {
        s.plate(&[[k * 28., 94., 16.], [k * 36., 84., -4.], [k * 34., 68., -40.], [k * 26., 58., -22.], [k * 28., 66., 10.]], [6., 0., 0.], dark);
        s.plate(&[[k * 32., 84., -10.], [k * 40., 72., -52.], [k * 32., 60., -30.]], [5., 0., 0.], crest);
    }
    s.on(FACE).ball([0., 104., 32.], [21., 20., 21.], 8, 0., 0, plume);
    s.tube(4, &[([0., 104., 46.], 12.), ([0., 100., 68.], 8.), ([0., 86., 88.], 0.8)], beak);
    s.tube(4, &[([0., 95., 46.], 8.), ([0., 87., 70.], 1.)], [196, 132, 62]);
    eyes(&mut s, [14., 111., 46.], 4., [255, 244, 200]);
    for (z, y, x) in [(20., 146., 0.), (14., 138., -11.), (14., 138., 11.)] {
        s.tube(4, &[([x * 0.4, 118., 28.], 6.), ([x, y, z - 10.], 1.)], crest);
    }
    s.on(TAIL);
    for k in [-1., 0., 1.] {
        let edge = [[k * 5. - 4., 76., -36.], [k * 5. + 4., 76., -36.], [k * 22. + 7., 92., -78.], [k * 22. - 7., 92., -78.]];
        s.plate(&edge, [0., 4., 0.], if k == 0. { crest } else { dark });
    }
    for (i, l) in b.legs.iter().enumerate() {
        s.on(THIGH + 2 * i).tube(6, &[([l[0], 58., l[2]], 12.), ([l[0], 22., l[2]], 4.)], dark);
        s.on(THIGH + 2 * i + 1).tube(4, &[([l[0], 24., l[2]], 3.6), ([l[0], 4., l[2]], 3.2)], beak);
        for a in [-1., 0., 1.] {
            s.tube(4, &[([l[0], 3., l[2]], 3.4), ([l[0] + a * 9., 2., l[2] + 20.], 1.)], beak);
        }
    }
    Figure { rig: beast_rig(&b), shape: s, scale: 0.9, size: [60., 135., 85.] }
}

/// A winged dragon that hangs in the air. Its colours: skin, dark, wings, shine.
pub fn dragon([skin, dark, wing, shine]: [Colour; 4], scale: f32) -> Figure {
    const NECK: usize = 2;
    const TOP: usize = 3;
    const WING: [usize; 2] = [4, 6];
    const TIP: [usize; 2] = [5, 7];
    const BACK: usize = 8;
    const END: usize = 9;
    const LEGS: usize = 10;
    let bones = vec![
        ("root", None, [0.; 3]),
        ("body", Some(0), [0., 150., 0.]),
        ("neck", Some(1), [0., 176., 56.]),
        ("head", Some(2), [0., 226., 96.]),
        ("wing_l", Some(1), [-30., 186., 18.]),
        ("tip_l", Some(4), [-120., 214., 6.]),
        ("wing_r", Some(1), [30., 186., 18.]),
        ("tip_r", Some(6), [120., 214., 6.]),
        ("tail", Some(1), [0., 140., -62.]),
        ("end", Some(8), [0., 122., -128.]),
        ("legs", Some(1), [0., 124., -8.]),
    ];
    let mut s = Shape::default();
    s.on(BODY).tube(10, &[([0., 140., -76.], 20.), ([0., 146., -40.], 38.), ([0., 154., 8.], 46.), ([0., 168., 46.], 36.), ([0., 182., 66.], 22.)], skin);
    s.tube(8, &[([0., 122., -44.], 24.), ([0., 124., 6.], 30.), ([0., 146., 48.], 24.)], [232, 214, 178]);
    for (z, y) in [(-52., 190.), (-20., 206.), (14., 214.), (44., 216.)] {
        s.tube(4, &[([0., y - 30., z + 6.], 11.), ([0., y + 8., z - 18.], 1.)], dark);
    }
    s.on(NECK).tube(8, &[([0., 172., 50.], 26.), ([0., 204., 74.], 19.), ([0., 228., 96.], 17.)], skin);
    s.tube(4, &[([0., 204., 62.], 9.), ([0., 232., 44.], 1.)], dark);
    s.on(TOP).ball([0., 232., 104.], [23., 20., 25.], 8, 0., 0, skin);
    s.tube(6, &[([0., 230., 116.], 18.), ([0., 224., 146.], 13.), ([0., 220., 160.], 8.)], skin);
    s.tube(6, &[([0., 214., 112.], 13.), ([0., 207., 146.], 6.)], dark);
    eyes(&mut s, [17., 240., 120.], 5.5, shine);
    for k in [-1., 1.] {
        s.tube(5, &[([k * 13., 246., 98.], 8.), ([k * 26., 268., 72.], 5.5), ([k * 28., 288., 40.], 1.)], dark);
    }
    for (i, k) in [(0, -1.), (1, 1.)] {
        s.on(WING[i]).tube(5, &[([k * 26., 184., 20.], 11.), ([k * 122., 216., 8.], 7.)], skin);
        s.plate(&[[k * 28., 184., 14.], [k * 122., 215., 4.], [k * 128., 194., -84.], [k * 76., 182., -66.], [k * 30., 164., -58.]], [0., 3., 0.], wing);
        s.on(TIP[i]).tube(5, &[([k * 120., 216., 8.], 7.), ([k * 232., 204., -34.], 1.5)], skin);
        s.tube(4, &[([k * 120., 216., 6.], 5.), ([k * 128., 193., -92.], 1.)], skin);
        s.plate(&[[k * 121., 215., 4.], [k * 230., 203., -34.], [k * 196., 192., -84.], [k * 166., 196., -72.], [k * 128., 193., -84.]], [0., 3., 0.], wing);
        s.on(LEGS).ball([k * 32., 116., -26.], [19., 25., 22.], 7, 0., 0, skin);
        s.tube(5, &[([k * 34., 104., -24.], 11.), ([k * 36., 74., -40.], 7.)], skin);
        for a in [-1., 0., 1.] {
            s.tube(4, &[([k * 36., 76., -40.], 5.), ([k * 36. + a * 9., 60., -24.], 1.)], dark);
        }
    }
    s.on(BACK).tube(7, &[([0., 142., -66.], 22.), ([0., 130., -100.], 17.), ([0., 122., -132.], 12.)], skin);
    s.on(END).tube(6, &[([0., 123., -126.], 12.5), ([0., 120., -170.], 7.), ([0., 128., -206.], 2.)], skin);
    s.plate(&[[0., 126., -196.], [-20., 128., -214.], [0., 134., -250.], [20., 128., -214.]], [0., 5., 0.], shine);
    let mut rig = Rig::new(bones);
    // a beat of the wings, `by` large, and what goes with it
    let fly = |t: f32, by: f32, f: &mut Frame| {
        for (i, k) in [(0, -1.), (1, 1.)] {
            f.turn(WING[i], [0., 0., k * (6. + 26. * wave(t)) * by]);
            f.turn(TIP[i], [0., 0., k * (-4. + 26. * wave(t - 0.18)) * by]);
        }
        f.shift(BODY, [0., -9. * wave(t - 0.05) * by, 0.]);
        f.turn(BACK, [5. * wave(t - 0.2), 0., 0.]);
        f.turn(END, [8. * wave(t - 0.35), 0., 0.]);
        f.turn(LEGS, [6. * wave(t - 0.1), 0., 0.]);
    };
    rig.add("Idle1", 2.5, true, |t, f| {
        fly(t * 2., 1., f);
        f.turn(BACK, [0., 9. * wave(t), 0.]);
        f.turn(NECK, [4. * wave(t), 7. * wave(t), 0.]);
        f.turn(TOP, [-4. * wave(t), 5. * wave(t), 0.]);
    });
    let run = rig.add("Run", 0.8334, true, |t, f| {
        fly(t, 1.2, f);
        f.turn(BODY, [12., 0., 0.]);
        f.turn(NECK, [14., 0., 0.]);
        f.turn(TOP, [-20., 0., 0.]);
        f.turn(LEGS, [30., 0., 0.]);
    });
    run.pace = Some(330.);
    for (name, a) in [("Attack1", 1.), ("Attack2", -1.), ("Crit", 0.), ("Spell1", 0.), ("Spell2", 0.6), ("Spell3", -0.6), ("Spell4", 0.)] {
        rig.add(name, 1., false, |t, f| {
            fly(0., 1., f);
            let back: &[(usize, V)] =
                &[(BODY, [-14., 0., 0.]), (NECK, [-30., 22. * a, 0.]), (TOP, [-12., 0., 0.]), (WING[0], [0., 0., -26.]), (WING[1], [0., 0., 26.])];
            let hit: &[(usize, V)] =
                &[(BODY, [12., 0., 0.]), (NECK, [40., -14. * a, 0.]), (TOP, [-14., 0., 0.]), (WING[0], [0., 0., 32.]), (WING[1], [0., 0., -32.])];
            f.keys(t, &[(0., &[]), (0.17, back), (0.3, hit), (0.42, hit), (0.95, &[])]);
            f.shift(BODY, [0., 0., 36. * (smooth(t / 0.3) - smooth((t - 0.4) / 0.45))]);
        });
    }
    still(&mut rig, 150., |f, k| {
        f.turn(BODY, [4. * k, 0., 16. * k]);
        f.turn(NECK, [58. * k, 20. * k, 0.]);
        f.turn(TOP, [-20. * k, 0., 0.]);
        for (i, s) in [(0, -1.), (1, 1.)] {
            f.turn(WING[i], [0., 0., s * -28. * k]);
            f.turn(TIP[i], [0., 0., s * -6. * k]);
        }
        f.turn(LEGS, [60. * k, 0., 0.]);
    });
    Figure { rig, shape: s, scale, size: [115., 265., 170.] }
}

/// A great worm that stands up out of the ground.
pub fn worm() -> Figure {
    let (skin, belly, spine, shine) = ([112, 82, 158], [196, 150, 190], [62, 46, 98], [180, 255, 130]);
    const TOP: usize = 5;
    const JAW: usize = 6;
    let at: [V; 5] = [[0., 30., -40.], [0., 130., -84.], [0., 240., -70.], [0., 330., -14.], [0., 372., 60.]];
    let r = [104., 92., 78., 66., 52.];
    let bones = vec![
        ("root", None, [0.; 3]),
        ("body", Some(0), at[0]),
        ("one", Some(1), at[1]),
        ("two", Some(2), at[2]),
        ("three", Some(3), at[3]),
        ("head", Some(4), at[4]),
        ("jaw", Some(5), [0., 356., 84.]),
    ];
    let mut s = Shape::default();
    s.on(0).ball([0., 8., -34.], [150., 40., 140.], 11, 0.3, 77, [82, 74, 92]);
    for i in 0..4 {
        let (from, to) = (at[i], at[i + 1]);
        let d = sub(to, from);
        s.on(BODY + i).tube(10, &[(from, r[i]), (mul(add(from, to), 0.5), (r[i] + r[i + 1]) * 0.52), (to, r[i + 1])], skin);
        // belly plates, spines, and small arms at the sides
        let front = |p: V, k: f32| add(p, mul([0., -d[2], d[1]], k / (d[1] * d[1] + d[2] * d[2]).sqrt()));
        for q in [0.3, 0.75] {
            let p = add(from, mul(d, q));
            s.tube(6, &[(front(add(p, mul(d, -0.17)), r[i] * 0.66), r[i] * 0.42), (front(add(p, mul(d, 0.17)), r[i + 1] * 0.68), r[i] * 0.44)], belly);
            s.tube(4, &[(front(p, -r[i] * 0.8), 18.), (front(add(p, [0., 34., 0.]), -r[i] - 62.), 1.5)], spine);
        }
        for k in [-1., 1.] {
            let p = add(from, mul(d, 0.55));
            let arm = [(add(p, [k * r[i] * 0.8, 0., 10.]), 14.), (add(p, [k * (r[i] + 42.), 16., 46.]), 10.), (add(p, [k * (r[i] + 18.), 0., 96.]), 1.5)];
            s.tube(5, &arm, spine);
        }
    }
    s.on(TOP).ball([0., 382., 84.], [62., 48., 62.], 10, 0., 0, skin);
    s.tube(7, &[([0., 386., 110.], 46.), ([0., 374., 156.], 32.), ([0., 362., 180.], 14.)], skin);
    for (x, y, z, q) in [(34., 408., 120., 10.), (46., 390., 108., 8.), (24., 418., 104., 7.)] {
        eyes(&mut s, [x, y, z], q, shine);
    }
    for k in [-1., 1.] {
        s.tube(5, &[([k * 40., 410., 70.], 17.), ([k * 86., 450., 50.], 11.), ([k * 104., 494., 72.], 1.5)], spine);
        s.tube(5, &[([k * 46., 368., 116.], 15.), ([k * 74., 346., 158.], 10.), ([k * 40., 332., 208.], 1.5)], belly);
    }
    s.on(JAW).tube(6, &[([0., 344., 92.], 34.), ([0., 330., 134.], 24.), ([0., 330., 164.], 8.)], belly);
    let mut rig = Rig::new(bones);
    let sway = |t: f32, f: &mut Frame| {
        for i in 0..4 {
            let late = i as f32 * 0.12;
            f.turn(BODY + 1 + i, [2.5 * wave(t - late), 3. * wave(t - late), 3.5 * wave(t - late * 1.2)]);
        }
        f.turn(JAW, [5. + 5. * wave(t), 0., 0.]);
    };
    rig.add("Idle1", 4., true, sway);
    rig.add("Run", 2., true, sway).pace = Some(330.);
    for (name, a) in [("Attack1", 1.), ("Attack2", -1.), ("Crit", 0.), ("Spell1", 0.), ("Spell2", 0.8), ("Spell3", -0.8), ("Spell4", 0.)] {
        rig.add(name, 1., false, |t, f| {
            sway(0., f);
            let bend = |x: f32, y: f32| [(2, [x * 0.6, y * 0.6, 0.]), (3, [x, y, 0.]), (4, [x, y, 0.]), (TOP, [-x * 0.8, 0., 0.]), (JAW, [18., 0., 0.])];
            f.keys(t, &[(0., &[]), (0.17, &bend(-15., 13. * a)), (0.3, &bend(24., -11. * a)), (0.42, &bend(24., -11. * a)), (0.95, &[])]);
        });
    }
    still(&mut rig, 30., |f, k| {
        for (b, v) in [(2, [26., 0., 10.]), (3, [38., 0., 14.]), (4, [28., 0., 10.]), (TOP, [-14., 0., 26.]), (JAW, [22., 0., 0.])] {
            f.turn(b, v.map(|x: f32| x * k));
        }
        f.shift(BODY, [0., -70. * k, 0.]);
    });
    Figure { rig, shape: s, scale: 1., size: [190., 420., 260.] }
}

/// Somebody's helper: a small floating spirit in the team's colour.
pub fn spirit(red: bool) -> Figure {
    let [main, deep, light, shine] = team(red);
    let mut s = Shape::default();
    s.on(BODY).ball([0., 66., 0.], [30., 28., 30.], 9, 0., 0, main);
    s.stack([0.; 3], 9, &[(4., 1., 1., -22.), (24., 13., 13., -8.), (48., 27., 26., 0.), (56., 29., 29., 0.)], deep);
    s.on(FACE);
    eyes(&mut s, [11., 70., 26.], 6., shine);
    for k in [-1., 1.] {
        s.tube(4, &[([k * 14., 88., -2.], 8.), ([k * 26., 116., -14.], 1.)], light);
    }
    s.on(TAIL);
    for k in [-1., 1.] {
        s.ball([k * 42., 58., 8.], [9.; 3], 6, 0., 0, light);
    }
    let bones = vec![("root", None, [0.; 3]), ("body", Some(0), [0., 60., 0.]), ("head", Some(1), [0., 66., 0.]), ("hands", Some(1), [0., 58., 0.])];
    let mut rig = Rig::new(bones);
    rig.add("Idle1", 2., true, |t, f| {
        f.shift(BODY, [0., 6. * wave(t), 0.]);
        f.shift(TAIL, [0., 5. * wave(t + 0.3), 0.]);
    });
    let run = rig.add("Run", 0.8334, true, |t, f| {
        f.shift(BODY, [0., 5. * wave(t), 0.]);
        f.turn(BODY, [20., 0., 0.]);
        f.shift(TAIL, [0., 4. * wave(t + 0.3), -8.]);
    });
    run.pace = Some(330.);
    for name in ["Attack1", "Attack2", "Crit", "Spell1", "Spell2", "Spell3", "Spell4"] {
        rig.add(name, 1., false, |t, f| {
            f.keys(t, &[(0., &[]), (0.17, &[(BODY, [-20., 0., 0.])]), (0.3, &[(BODY, [28., 0., 0.])]), (0.8, &[])]);
            f.shift(TAIL, [0., 0., 30. * (smooth(t / 0.3) - smooth((t - 0.35) / 0.4))]);
        });
    }
    still(&mut rig, 60., |f, k| f.0[BODY].size = [1. + 0.4 * k, 1. - 0.75 * k, 1. + 0.4 * k]);
    Figure { rig, shape: s, scale: 1., size: [45., 115., 70.] }
}
