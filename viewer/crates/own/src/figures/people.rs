//! What goes on two legs: champions by class, minions, and the large stone ones of the jungle.
use super::rig::*;
use super::shape::*;
use super::Class;

pub const HIPS: usize = 1;
pub const CHEST: usize = 2;
pub const HEAD: usize = 3;
/// Shoulder and elbow, thigh and knee: the left ones, then the right ones.
pub const ARM: [usize; 2] = [4, 6];
pub const FORE: [usize; 2] = [5, 7];
pub const LEG: [usize; 2] = [8, 10];
pub const SHIN: [usize; 2] = [9, 11];
const CLOTH: usize = 12;
/// -1 left, 1 right.
const SIDES: [(usize, f32); 2] = [(0, -1.), (1, 1.)];
const HIP: f32 = 84.;
const REACH: f32 = 46.;

pub const STEEL: Colour = [168, 178, 192];
pub const DARK: Colour = [46, 50, 62];
pub const LEATHER: Colour = [112, 80, 58];
pub const CREAM: Colour = [232, 222, 200];
pub const GOLD: Colour = [226, 178, 82];
pub const SKIN: Colour = [226, 182, 148];
pub const WOOD: Colour = [128, 88, 54];

/// The team's colour: usual, dark, light, shining.
pub fn team(red: bool) -> [Colour; 4] {
    if red {
        [[206, 56, 52], [128, 32, 38], [240, 118, 96], [255, 140, 104]]
    } else {
        [[48, 112, 220], [28, 58, 134], [104, 170, 246], [150, 236, 255]]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Fight {
    Shoot,
    Staff,
    Knives,
    Sword,
    Shield,
    Fists,
}

fn bones(wide: f32) -> Vec<(&'static str, Option<u16>, V)> {
    let mut b = vec![("root", None, [0.; 3]), ("hips", Some(0), [0., HIP, 0.]), ("chest", Some(1), [0., 100., 0.]), ("head", Some(2), [0., 148., 2.])];
    for (_, s) in SIDES {
        let (up, low) = if s < 0. { ("arm_l", "fore_l") } else { ("arm_r", "fore_r") };
        b.push((up, Some(CHEST as u16), [s * wide, 136., 0.]));
        b.push((low, Some(b.len() as u16 - 1), [s * (wide + 5.), 110., 0.]));
    }
    for (_, s) in SIDES {
        let (up, low) = if s < 0. { ("leg_l", "shin_l") } else { ("leg_r", "shin_r") };
        b.push((up, Some(HIPS as u16), [s * 13., HIP, 0.]));
        b.push((low, Some(b.len() as u16 - 1), [s * 13., 44., 0.]));
    }
    b.push(("cloth", Some(CHEST as u16), [0., 138., -14.]));
    b
}

/// How the arms are held when nothing happens.
fn stance(fight: Fight, f: &mut Frame) {
    let [l, r] = ARM;
    let [fl, fr] = FORE;
    let list: &[(usize, V)] = match fight {
        Fight::Shoot => &[(l, [-30., 0., -14.]), (fl, [-48., 0., 0.]), (r, [-12., 0., 12.]), (fr, [-70., -25., 0.])],
        Fight::Staff => &[(r, [-14., 0., 20.]), (fr, [-78., 0., 0.]), (l, [-8., 0., -16.]), (fl, [-40., 20., 0.])],
        Fight::Knives => {
            &[(l, [10., 0., -26.]), (fl, [-62., 0., 0.]), (r, [10., 0., 26.]), (fr, [-62., 0., 0.]), (CHEST, [12., 0., 0.]), (HEAD, [-10., 0., 0.])]
        }
        Fight::Sword => &[(r, [-16., 0., 26.]), (fr, [-92., 0., 0.]), (l, [4., 0., -16.]), (fl, [-28., 0., 0.])],
        Fight::Shield => &[(l, [-28., 0., -10.]), (fl, [-62., 26., 0.]), (r, [2., 0., 20.]), (fr, [-58., 0., 0.])],
        Fight::Fists => &[(l, [-6., 0., -18.]), (fl, [-24., 0., 0.]), (r, [-6., 0., 18.]), (fr, [-24., 0., 0.])],
    };
    list.iter().for_each(|(b, v)| f.turn(*b, *v));
}

fn moves(rig: &mut Rig, fight: Fight, heavy: bool) {
    let [l, r] = ARM;
    let [fl, fr] = FORE;
    let [ll, lr] = LEG;
    let [sl, sr] = SHIN;
    let calm = move |t: f32, f: &mut Frame| {
        stance(fight, f);
        f.turn(CHEST, [1.5 * wave(t), 0., 0.]);
        f.turn(HEAD, [-1.5 * wave(t), 3. * wave(t), 0.]);
        f.turn(l, [0., 0., -2. * wave(t + 0.1)]);
        f.turn(r, [0., 0., 2. * wave(t + 0.1)]);
        f.turn(CLOTH, [5. + 3. * wave(t + 0.3), 0., 0.]);
        f.shift(HIPS, [0., -1.2 + 1.2 * wave(t), 0.]);
        // one foot a little ahead
        for (leg, a) in [(ll, -9.), (lr, 9.)] {
            f.turn(leg, [a, 0., 0.]);
        }
    };
    rig.add("Idle1", 2.5, true, calm);
    let round = if heavy { 0.75 } else { 0.5834 };
    let run = |lean: f32| {
        move |t: f32, f: &mut Frame| {
            stance(fight, f);
            let mut drop = 0f32;
            for ((leg, shin), phase) in LEG.into_iter().zip(SHIN).zip([0., 0.5]) {
                let (a, b, d) = step(t + phase, HIP, REACH);
                f.turn(leg, [a, 0., 0.]);
                f.turn(shin, [b, 0., 0.]);
                drop = drop.max(d);
            }
            let s = (t * std::f32::consts::TAU).cos();
            let arms = if matches!(fight, Fight::Knives | Fight::Fists | Fight::Sword) { 34. } else { 15. };
            f.shift(HIPS, [0., -drop, 0.]);
            f.turn(HIPS, [0., 7. * s, 0.]);
            f.turn(CHEST, [lean, -13. * s, 0.]);
            f.turn(HEAD, [-lean * 0.7, 6. * s, 0.]);
            f.turn(l, [arms * s, 0., 0.]);
            f.turn(r, [-arms * s, 0., 0.]);
            f.turn(CLOTH, [34. + lean + 7. * wave(2. * t), 0., 0.]);
        }
    };
    let steps = if heavy { REACH / 0.75 * 4. } else { pace(REACH, 0.5834) };
    rig.add("Run", round, true, run(if heavy { 8. } else { 13. })).pace = Some(steps);
    rig.add("Run_Fast", round, true, run(26.)).pace = Some(steps);

    // blows: back, the moment it goes off (at 0.3 s of 1), the way back
    let mut blow = |name: &'static str, back: &[(usize, V)], hit: &[(usize, V)]| {
        rig.add(name, 1., false, |t, f| {
            calm(0., f);
            f.keys(t, &[(0., &[]), (0.17, back), (0.3, hit), (0.44, hit), (0.95, &[])]);
        });
    };
    // (a robe hides the legs only while they stay under it)
    let k = if fight == Fight::Staff { 0.35 } else { 1. };
    let ahead = [(ll, [-22. * k, 0., 0.]), (sl, [18. * k, 0., 0.]), (lr, [16. * k, 0., 0.]), (sr, [12. * k, 0., 0.])];
    let mut go = |name, back: &[(usize, V)], hit: &[(usize, V)]| blow(name, back, &[hit, &ahead].concat());
    match fight {
        Fight::Shoot => {
            let aim = [(l, [-52., 0., 14.]), (fl, [44., 0., 0.]), (CHEST, [0., 24., 0.]), (HEAD, [0., -20., 0.])];
            let drawn = [&aim[..], &[(r, [-62., 0., 34.]), (fr, [-42., 0., 0.])]].concat();
            let loose = [&aim[..], &[(r, [-40., 0., 62.]), (fr, [10., 0., 0.]), (HIPS, [-5., 0., 0.])]].concat();
            go("Attack1", &drawn, &loose);
            go("Attack2", &drawn, &[&loose[..], &[(CHEST, [-6., 12., 0.])]].concat());
            go("Crit", &[&drawn[..], &[(HIPS, [-10., 0., 0.])]].concat(), &[&loose[..], &[(HIPS, [-8., 0., 0.]), (CHEST, [-8., 0., 0.])]].concat());
        }
        Fight::Staff => {
            let back = [(r, [34., 0., 16.]), (fr, [-24., 0., 0.]), (CHEST, [-8., 26., 0.]), (l, [-30., 0., -10.])];
            go("Attack1", &back, &[(r, [-62., 0., -6.]), (fr, [52., 0., 0.]), (CHEST, [14., -24., 0.]), (l, [26., 0., -20.])]);
            go(
                "Attack2",
                &[(l, [18., 0., -40.]), (fl, [-60., 0., 0.]), (CHEST, [-6., -24., 0.])],
                &[(l, [-76., 0., 10.]), (fl, [36., 0., 0.]), (CHEST, [12., 24., 0.])],
            );
            go("Crit", &[(r, [-110., 0., 10.]), (CHEST, [-14., 0., 0.])], &[(r, [-46., 0., -6.]), (fr, [40., 0., 0.]), (CHEST, [24., 0., 0.])]);
        }
        Fight::Knives => {
            go(
                "Attack1",
                &[(r, [38., 0., 40.]), (CHEST, [0., 34., 0.])],
                &[(r, [-46., 0., -34.]), (fr, [56., 0., 0.]), (CHEST, [14., -40., 0.]), (HEAD, [0., 30., 0.])],
            );
            go(
                "Attack2",
                &[(l, [38., 0., -40.]), (CHEST, [0., -34., 0.])],
                &[(l, [-46., 0., 34.]), (fl, [56., 0., 0.]), (CHEST, [14., 40., 0.]), (HEAD, [0., -30., 0.])],
            );
            go(
                "Crit",
                &[(l, [-130., 0., -20.]), (r, [-130., 0., 20.]), (CHEST, [-20., 0., 0.])],
                &[(l, [-34., 0., 26.]), (r, [-34., 0., -26.]), (fl, [54., 0., 0.]), (fr, [54., 0., 0.]), (CHEST, [32., 0., 0.])],
            );
        }
        Fight::Sword => {
            go(
                "Attack1",
                &[(r, [-150., 0., 34.]), (fr, [-30., 0., 0.]), (CHEST, [-12., 30., 0.])],
                &[(r, [-22., 0., -26.]), (fr, [82., 0., 0.]), (CHEST, [26., -34., 0.]), (HEAD, [-12., 24., 0.])],
            );
            go(
                "Attack2",
                &[(r, [-60., 0., -70.]), (fr, [-40., 0., 0.]), (CHEST, [0., -50., 0.])],
                &[(r, [-30., 0., 48.]), (fr, [82., 0., 0.]), (CHEST, [12., 44., 0.]), (HEAD, [0., -30., 0.])],
            );
            go(
                "Crit",
                &[(r, [-170., 0., 10.]), (l, [-150., 0., -10.]), (CHEST, [-24., 0., 0.])],
                &[(r, [-12., 0., -20.]), (l, [-30., 0., 20.]), (fr, [82., 0., 0.]), (CHEST, [42., 0., 0.]), (HEAD, [-24., 0., 0.])],
            );
        }
        Fight::Shield => {
            go(
                "Attack1",
                &[(r, [-120., 0., 30.]), (fr, [-30., 0., 0.]), (CHEST, [-8., 30., 0.])],
                &[(r, [-34., 0., -18.]), (fr, [48., 0., 0.]), (CHEST, [22., -30., 0.])],
            );
            go("Attack2", &[(l, [30., 0., -16.]), (CHEST, [0., -34., 0.])], &[(l, [-46., 0., 10.]), (fl, [30., 0., 0.]), (CHEST, [14., 34., 0.])]);
            go("Crit", &[(r, [-160., 0., 10.]), (CHEST, [-22., 0., 0.])], &[(r, [-24., 0., -10.]), (fr, [48., 0., 0.]), (CHEST, [38., 0., 0.])]);
        }
        Fight::Fists => {
            go("Attack1", &[(r, [-150., 0., 24.]), (CHEST, [-10., 28., 0.])], &[(r, [-62., 0., -16.]), (CHEST, [28., -28., 0.])]);
            go("Attack2", &[(l, [-150., 0., -24.]), (CHEST, [-10., -28., 0.])], &[(l, [-62., 0., 16.]), (CHEST, [28., 28., 0.])]);
            go(
                "Crit",
                &[(r, [-165., 0., 12.]), (l, [-165., 0., -12.]), (CHEST, [-20., 0., 0.])],
                &[(r, [-60., 0., -10.]), (l, [-60., 0., 10.]), (CHEST, [40., 0., 0.])],
            );
        }
    }
    // spells: a throw, a sign with the free hand, a sweep low down, everything upwards
    go("Spell1", &[(r, [30., 0., 26.]), (CHEST, [-6., 32., 0.])], &[(r, [-84., 0., -8.]), (fr, [44., 0., 0.]), (CHEST, [14., -28., 0.])]);
    go("Spell2", &[(l, [10., 0., -50.]), (CHEST, [0., -20., 0.])], &[(l, [-130., 0., 6.]), (fl, [34., 0., 0.]), (CHEST, [-6., 16., 0.])]);
    go(
        "Spell3",
        &[(r, [-20., 0., -50.]), (l, [-20., 0., 50.]), (CHEST, [26., 0., 0.])],
        &[(r, [-40., 0., 66.]), (l, [-40., 0., -66.]), (CHEST, [10., 0., 0.])],
    );
    rig.add("Spell4", 1.2, false, |t, f| {
        calm(0., f);
        let up: &[(usize, V)] = &[
            (r, [-150., 0., 20.]),
            (l, [-150., 0., -20.]),
            (fr, [40., 0., 0.]),
            (fl, [40., 0., 0.]),
            (CHEST, [-16., 0., 0.]),
            (HEAD, [-14., 0., 0.]),
            (CLOTH, [40., 0., 0.]),
        ];
        f.keys(t, &[(0., &[]), (0.12, &[(CHEST, [22., 0., 0.]), (r, [20., 0., 0.]), (l, [20., 0., 0.])]), (0.3, up), (0.55, up), (1., &[])]);
        f.shift(HIPS, [0., 26. * (smooth(t / 0.3) - smooth((t - 0.5) / 0.35)), 0.]);
    });
    rig.add("Dash", 0.5, true, |t, f| {
        stance(fight, f);
        f.shift(HIPS, [0., -14., 0.]);
        for (b, v) in [
            (HIPS, [22., 0., 0.]),
            (CHEST, [16., 0., 0.]),
            (HEAD, [-26., 0., 0.]),
            (ll, [-64., 0., 0.]),
            (sl, [54., 0., 0.]),
            (lr, [30., 0., 0.]),
            (sr, [26., 0., 0.]),
            (l, [44., 0., -16.]),
            (r, [44., 0., 16.]),
        ] {
            f.turn(b, v);
        }
        f.turn(CLOTH, [58. + 6. * wave(t), 0., 0.]);
    });
    rig.add("Stunned", 1.4, true, |t, f| {
        stance(fight, f);
        f.shift(HIPS, [0., -6., 0.]);
        f.turn(CHEST, [20., 0., 7. * wave(t)]);
        f.turn(HEAD, [18. + 6. * wave(t + 0.25), 0., 16. * wave(t)]);
        for (leg, shin) in LEG.into_iter().zip(SHIN) {
            f.turn(leg, [-20., 0., 0.]);
            f.turn(shin, [34., 0., 0.]);
        }
        for (i, s) in SIDES {
            f.turn(ARM[i], [16., 0., s * (8. + 4. * wave(t))]);
            f.turn(FORE[i], [30., 0., 0.]);
        }
        f.turn(CLOTH, [-14., 0., 0.]);
    });
    rig.add("Knockup", 0.9, true, |t, f| {
        f.turn(HIPS, [-62. + 6. * wave(t), 0., 0.]);
        f.turn(CHEST, [-16., 0., 0.]);
        f.turn(HEAD, [-14., 0., 0.]);
        for (i, s) in SIDES {
            f.turn(ARM[i], [-50. + 16. * wave(t + 0.5 * i as f32), 0., s * 74.]);
            f.turn(FORE[i], [-20., 0., 0.]);
            f.turn(LEG[i], [-34. + 16. * wave(t + 0.5 * i as f32), 0., s * 8.]);
            f.turn(SHIN[i], [36., 0., 0.]);
        }
        f.turn(CLOTH, [46., 0., 0.]);
    });
    rig.add("Death", 1.2, false, |t, f| {
        calm(0., f);
        let down: &[(usize, V)] = &[
            (CHEST, [-8., 0., 0.]),
            (HEAD, [-12., 34., 0.]),
            (l, [-30., 0., -72.]),
            (r, [-24., 0., 78.]),
            (fl, [30., 0., 0.]),
            (fr, [30., 0., 0.]),
            (ll, [-10., 0., -10.]),
            (lr, [-16., 0., 14.]),
            (sr, [22., 0., 0.]),
            (CLOTH, [6., 0., 0.]),
        ];
        let reel: &[(usize, V)] =
            &[(CHEST, [-26., 12., 0.]), (HEAD, [-24., 0., 0.]), (l, [-50., 0., -40.]), (r, [-50., 0., 40.]), (sl, [30., 0., 0.]), (sr, [30., 0., 0.])];
        f.keys(t, &[(0., &[]), (0.22, reel), (0.6, down)]);
        let k = ((t - 0.12) / 0.48).clamp(0., 1.);
        f.turn(HIPS, [-84. * k * k, 0., 0.]);
        f.shift(HIPS, [0., (18. - HIP) * k * k + 3. * wave(((t - 0.6) / 0.24).clamp(0., 0.5)), -26. * k]);
    });
    for name in ["Respawn", "Spawn"] {
        rig.add(name, 1.2, false, |t, f| {
            calm(0., f);
            let k = 1. - smooth(t / 0.8);
            f.shift(HIPS, [0., -40. * k, 0.]);
            for (b, v) in [(CHEST, [38., 0., 0.]), (HEAD, [24., 0., 0.]), (ll, [-80., 0., 0.]), (sl, [96., 0., 0.]), (lr, [-18., 0., 0.]), (sr, [98., 0., 0.])]
            {
                f.turn(b, v.map(|x| x * k));
            }
        });
    }
    let hover = move |t: f32, f: &mut Frame, up: f32| {
        stance(fight, f);
        for (i, s) in SIDES {
            f.turn(ARM[i], [-24. * up, 0., s * (44. + 5. * wave(t)) * up]);
            f.turn(FORE[i], [-10. * up, 0., 0.]);
            f.turn(LEG[i], [6. * up, 0., s * 2.]);
            f.turn(SHIN[i], [14. * up, 0., 0.]);
        }
        f.turn(HEAD, [-14. * up, 0., 0.]);
        f.turn(CLOTH, [(20. + 8. * wave(t * 2.)) * up, 0., 0.]);
        f.shift(HIPS, [0., (12. + 5. * wave(t)) * up, 0.]);
    };
    rig.add("Channel", 2., true, move |t, f| hover(t, f, 1.));
    rig.add("Recall", 8., false, move |t, f| hover(t * 4., f, smooth(t * 12.)));
    rig.add("Recall_Winddown", 0.8, false, move |t, f| hover(0., f, 1. - smooth(t)));
}

struct Cut {
    fight: Fight,
    /// Half the width of the shoulders, and how thick arms and legs are.
    wide: f32,
    limb: f32,
    torso: Colour,
    arms: Colour,
    hands: Colour,
    legs: Colour,
    boots: Colour,
    belt: Colour,
}
/// Trunk, arms and legs; heads, clothes and arms to fight with come on top.
fn body(s: &mut Shape, c: &Cut) {
    let (w, l) = (c.wide, c.limb);
    s.on(HIPS).stack([0., 0., 0.], 8, &[(72., 15. + l * 0.3, 12., 0.), (84., w * 0.72, 15., 0.), (96., w * 0.66, 13.5, 0.)], c.legs);
    s.on(CHEST).stack([0., 0., 0.], 8, &[(92., w * 0.7, 14.5, 0.), (99., w * 0.72, 15., 0.)], c.belt);
    s.stack([0., 0., 0.], 8, &[(98., w * 0.68, 14., 0.), (122., w * 0.98, 19., 1.), (138., w * 0.92, 16., 0.), (148., 9., 9., 0.)], c.torso);
    for (i, k) in SIDES {
        let e = w + 5.;
        s.on(ARM[i]).tube(6, &[([k * (w - 2.), 138., 0.], l), ([k * e, 109., 0.], l * 0.85)], c.arms);
        s.on(FORE[i]).tube(6, &[([k * e, 113., 0.], l * 0.8), ([k * e, 104., 0.], l * 1.05), ([k * e, 88., 0.], l * 0.85)], c.hands);
        s.ball([k * e, 82., 0.], [l * 0.95, l, l * 1.05], 6, 0., 0, c.hands);
        s.on(LEG[i]).tube(6, &[([k * 13., 86., 0.], l * 1.35), ([k * 13., 42., 0.], l)], c.legs);
        s.on(SHIN[i]).tube(6, &[([k * 13., 46., 0.], l * 1.02), ([k * 13., 30., 0.], l * 1.3), ([k * 13., 8., 0.], l)], c.boots);
        s.stack([k * 13., 0., 0.], 6, &[(0., l * 1.15, l * 1.9, 5.), (7., l * 1.1, l * 1.7, 4.), (14., l * 0.9, l, 0.)], c.boots);
    }
}
fn head(s: &mut Shape, skin: Colour) {
    s.on(HEAD).stack([0., 0., 2.], 8, &[(146., 9., 9., 1.), (154., 15., 15., 2.), (168., 17.5, 17., 1.), (180., 13., 13., 0.), (185., 6., 6., -1.)], skin);
    for (_, k) in SIDES {
        s.block([k * 6.5, 165., 19.4], [2.4, 3., 1.2], 1., DARK);
    }
}
/// A cloak from the shoulders, bent in the middle so that it does not look like a board.
fn cloak(s: &mut Shape, wide: f32, long: f32, colour: Colour, lining: Colour) {
    s.on(CLOTH);
    for (_, k) in SIDES {
        let edge = [[0., 142., -14.], [k * wide * 0.72, 142., -9.], [k * wide * 1.02, 142. - long, -18.], [0., 142. - long - 8., -31.]];
        s.plate(&edge, [0., 0., 3.], colour);
        let low = 142. - long;
        s.plate(&[[0., low - 8., -31.5], [k * wide * 1.03, low, -18.5], [k * wide * 1.03, low + 7., -18.], [0., low - 1., -30.5]], [0., 0., 5.], lining);
    }
}
fn robe(s: &mut Shape, wide: f32, foot: f32, colour: Colour, hem: Colour) {
    s.on(HIPS).stack([0., 0., 0.], 10, &[(foot + 6., wide * 1.32, wide * 1.2, -1.), (62., wide * 0.95, wide * 0.8, 0.), (98., wide * 0.7, 15., 0.)], colour);
    s.stack([0., 0., 0.], 10, &[(foot, wide * 1.36, wide * 1.24, -1.), (foot + 8., wide * 1.34, wide * 1.22, -1.)], hem);
}
fn shoulders(s: &mut Shape, c: &Cut, size: f32, colour: Colour, rim: Colour) {
    for (i, k) in SIDES {
        let x = k * (c.wide + 1.);
        s.on(ARM[i]).ball([x, 139., 0.], [size, size * 0.8, size * 1.1], 8, 0., 0, colour);
        s.stack([x, 0., 0.], 8, &[(130., size * 1.08, size * 1.18, 0.), (134.5, size * 1.08, size * 1.18, 0.)], rim);
    }
}
/// Place of a fist at rest; what it holds points to where the figure looks.
fn fist(c: &Cut, right: bool) -> V {
    [if right { c.wide + 5. } else { -c.wide - 5. }, 82., 0.]
}
fn blade(s: &mut Shape, at: V, long: f32, half: f32, steel: Colour, guard: Colour) {
    let [x, y, z] = at;
    s.tube(5, &[([x, y, z - 13.], 2.8), ([x, y, z + 9.], 2.8)], LEATHER);
    s.ball([x, y, z - 15.], [4., 4., 4.], 5, 0., 0, guard);
    s.block([x, y, z + 11.], [3.4, half * 1.9, 3.2], 1., guard);
    let edge = [[x, y - half, z + 13.], [x, y + half, z + 13.], [x, y + half * 0.85, z + long * 0.8], [x, y, z + long], [x, y - half * 0.85, z + long * 0.8]];
    s.plate(&edge, [half * 0.55, 0., 0.], steel);
}
fn staff(s: &mut Shape, at: V, long: f32, wood: Colour) -> V {
    let [x, y, z] = at;
    s.tube(6, &[([x, y, z - 62.], 2.6), ([x, y, z], 3.4), ([x, y, z + long], 3.)], wood);
    [x, y, z + long]
}

pub fn champion(class: Class, red: bool) -> Figure {
    let [main, deep, light, shine] = team(red);
    let mut s = Shape::default();
    let base = Cut { fight: Fight::Sword, wide: 25., limb: 7.5, torso: main, arms: main, hands: LEATHER, legs: DARK, boots: LEATHER, belt: LEATHER };
    let c = match class {
        Class::Marksman => {
            let c = Cut { fight: Fight::Shoot, wide: 23., hands: LEATHER, torso: main, arms: CREAM, legs: DARK, ..base };
            body(&mut s, &c);
            head(&mut s, SKIN);
            // a hat with a wide brim and a feather
            s.on(HEAD).stack([0., 0., 2.], 10, &[(174., 31., 31., 0.), (178., 30., 30., 0.)], deep);
            s.stack([0., 0., 2.], 8, &[(177., 17., 17., 0.), (192., 14., 14., -2.), (196., 7., 7., -3.)], main);
            s.stack([0., 0., 2.], 8, &[(178., 17.8, 17.8, 0.), (183., 17., 17., 0.)], GOLD);
            s.plate(&[[13., 180., -4.], [23., 193., -26.], [20., 204., -48.], [13., 190., -24.]], [3., 0., 0.], light);
            cloak(&mut s, 24., 64., deep, GOLD);
            // quiver
            s.on(CHEST).tube(6, &[([-14., 106., -21.], 6.5), ([17., 152., -23.], 8.)], LEATHER);
            for (x, z) in [(15., -26.), (21., -20.), (17., -18.)] {
                s.tube(3, &[([x, 148., z], 1.4), ([x + 8., 166., z - 1.], 3.6)], CREAM);
            }
            // the bow: its string towards the shoulder
            let [x, y, z] = fist(&c, false);
            s.on(FORE[0]);
            for k in [-1., 1.] {
                s.tube(5, &[([x, y - 4., z], 5.), ([x, y - 5., z + k * 30.], 4.6), ([x, y + 10., z + k * 62.], 3.4), ([x, y + 27., z + k * 80.], 1.6)], light);
                s.tube(4, &[([x, y - 6., z + k * 17.], 6.4), ([x, y - 6., z + k * 24.], 6.4)], GOLD);
                s.tube(3, &[([x, y + 24., z], 0.8), ([x, y + 27., z + k * 79.], 0.8)], CREAM);
            }
            c
        }
        Class::Mage => {
            let c = Cut { fight: Fight::Staff, wide: 22., limb: 7., torso: main, arms: main, hands: SKIN, legs: main, belt: GOLD, ..base };
            body(&mut s, &c);
            robe(&mut s, 25., 6., main, GOLD);
            // a stripe down the front
            s.on(HIPS).plate(&[[-8., 96., 15.], [8., 96., 15.], [12., 14., 31.], [-12., 14., 31.]], [0., 0., 3.], deep);
            head(&mut s, SKIN);
            // the pointed hat, its tip bent back
            s.on(HEAD).stack([0., 0., 2.], 10, &[(173., 34., 34., 0.), (177., 33., 33., 0.)], deep);
            s.stack([0., 0., 2.], 8, &[(176., 19., 19., 0.), (184., 17.5, 17.5, 0.)], GOLD);
            s.stack([0., 0., 2.], 8, &[(183., 17.5, 17.5, 0.), (203., 10.5, 10.5, -5.), (219., 5., 5., -16.), (224., 1., 1., -28.)], main);
            // wide sleeves
            for (i, k) in SIDES {
                let x = k * (c.wide + 5.);
                s.on(FORE[i]).tube(7, &[([x, 114., 0.], 8.), ([x, 92., 0.], 14.)], main);
                s.tube(7, &[([x, 94., 0.], 14.), ([x, 90., 0.], 14.8)], GOLD);
            }
            s.on(CHEST).stack([0., 0., 0.], 8, &[(134., 30., 24., 0.), (141., 27., 21., 0.), (149., 12., 12., 0.)], deep);
            s.on(FORE[1]);
            let [x, y, z] = staff(&mut s, fist(&c, true), 78., WOOD);
            for k in 0..4 {
                let (a, b) = (k as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
                s.tube(4, &[([x, y, z - 4.], 2.6), ([x + a * 14., y + b * 14., z + 10.], 2.4), ([x + a * 11., y + b * 11., z + 27.], 1.)], GOLD);
            }
            s.ball([x, y, z + 15.], [12., 12., 12.], 8, 0., 0, shine);
            c
        }
        Class::Assassin => {
            let c = Cut { fight: Fight::Knives, wide: 22., limb: 6.8, torso: DARK, arms: DARK, hands: main, legs: DARK, boots: deep, belt: main };
            body(&mut s, &c);
            // hood and mask: two eyes in the dark
            s.on(HEAD).ball([0., 166., 3.], [13., 15., 13.], 8, 0., 0, DARK);
            for (_, k) in SIDES {
                s.block([k * 6., 167., 17.5], [3.2, 1.8, 1.4], 1., shine);
                s.plate(
                    &[[0., 190., 4.], [k * 19., 172., 15.], [k * 21., 150., 9.], [k * 17., 147., -14.], [0., 156., -22.], [0., 182., -21.]],
                    [0., 0., 7.],
                    main,
                );
                s.plate(&[[0., 191., 7.], [k * 19., 173., 18.], [k * 17., 171., 18.5], [0., 186., 9.]], [0., 0., 5.], light);
            }
            s.stack([0., 0., -6.], 8, &[(150., 19., 15., 0.), (168., 19., 16., 0.), (184., 13., 13., -2.), (192., 3., 3., -9.)], main);
            // a scarf whose ends fly
            s.on(CHEST).stack([0., 0., 0.], 8, &[(137., 21., 19., 1.), (147., 19., 18., 1.), (152., 12., 12., 1.)], main);
            s.on(CLOTH);
            for (k, x) in [(-1., 62.), (1., 78.)] {
                s.plate(
                    &[[k * 4., 146., -15.], [k * 15., 144., -15.], [k * 22., 146. - x, -30.], [k * 12., 138. - x, -34.]],
                    [0., 0., 3.],
                    if k > 0. { main } else { deep },
                );
            }
            for (i, k) in SIDES {
                s.on(ARM[i]).stack([k * 23., 0., 0.], 6, &[(131., 11., 12., 0.), (142., 10., 11., 0.), (148., 3., 3., 0.)], main);
                s.on(FORE[i]);
                blade(&mut s, fist(&c, k > 0.), 58., 6.5, STEEL, GOLD);
            }
            c
        }
        Class::Fighter => {
            let c = Cut { fight: Fight::Sword, wide: 28., limb: 9., torso: main, arms: SKIN, hands: STEEL, legs: DARK, boots: STEEL, belt: GOLD };
            body(&mut s, &c);
            head(&mut s, SKIN);
            // hair and a band around it
            s.on(HEAD).stack([0., 0., -1.], 8, &[(158., 15., 13., -7.), (172., 19., 18., -2.), (186., 15., 15., -2.), (192., 6., 6., -4.)], [84, 54, 38]);
            s.stack([0., 0., 2.], 8, &[(171., 19.4, 19.4, 0.), (177., 18.4, 18.4, 0.)], main);
            shoulders(&mut s, &c, 17., main, STEEL);
            s.on(CHEST).plate(&[[-13., 137., 18.], [13., 137., 18.], [9., 108., 21.], [0., 101., 19.], [-9., 108., 21.]], [0., 0., 6.], STEEL);
            cloak(&mut s, 30., 82., deep, GOLD);
            s.on(HIPS).plate(&[[-11., 94., 15.], [11., 94., 15.], [13., 50., 19.], [-13., 50., 19.]], [0., 0., 3.], main);
            s.on(FORE[1]);
            blade(&mut s, fist(&c, true), 104., 11.5, STEEL, GOLD);
            c
        }
        Class::Tank => {
            let c = Cut { fight: Fight::Shield, wide: 33., limb: 11.5, torso: STEEL, arms: DARK, hands: STEEL, legs: DARK, boots: STEEL, belt: GOLD };
            body(&mut s, &c);
            s.on(CHEST).stack([0., 0., 1.], 8, &[(98., 28., 21., 0.), (120., 36., 27., 2.), (140., 34., 23., 0.), (150., 17., 14., 0.)], main);
            // a closed helmet with horns
            s.on(HEAD).stack([0., 0., 2.], 8, &[(144., 16., 16., 0.), (166., 20., 20., 0.), (182., 15., 15., 0.), (190., 5., 5., -1.)], STEEL);
            s.block([0., 166., 20.], [11., 2.6, 3.], 1., shine);
            s.block([0., 156., 20.5], [2.2, 9., 3.], 1., DARK);
            for (_, k) in SIDES {
                s.tube(5, &[([k * 16., 174., 0.], 6.), ([k * 32., 180., 2.], 4.8), ([k * 39., 197., 7.], 1.)], CREAM);
            }
            shoulders(&mut s, &c, 22., main, GOLD);
            for (_, k) in SIDES {
                s.on(HIPS).plate(&[[k * 6., 96., 20.], [k * 29., 96., 11.], [k * 32., 58., 13.], [k * 9., 54., 25.]], [0., 0., 5.], main);
            }
            // the shield hangs before the left fist: out to the side at rest, ahead when the arm is up
            let [x, y, _] = fist(&c, false);
            s.on(FORE[0]).placed([x - 2., y - 9., 0.], [0., 0., 0.], |s| {
                let ring = |k: f32| {
                    [[-25., 0., 42.], [25., 0., 42.], [32., 0., 14.], [23., 0., -26.], [0., 0., -48.], [-23., 0., -26.], [-32., 0., 14.]].map(|p: V| mul(p, k))
                };
                s.plate(&ring(1.), [0., 7., 0.], GOLD);
                s.plate(&ring(0.86).map(|p| add(p, [0., -3., 0.])), [0., 8., 0.], main);
                s.placed_gem([0., -8., 4.], light);
            });
            // a hammer
            let [x, y, z] = fist(&c, true);
            s.on(FORE[1]).tube(6, &[([x, y, z - 24.], 3.4), ([x, y, z + 66.], 3.4)], WOOD);
            s.tube(6, &[([x, y - 27., z + 66.], 15.), ([x, y - 17., z + 66.], 12.5), ([x, y + 17., z + 66.], 12.5), ([x, y + 27., z + 66.], 15.)], STEEL);
            s.tube(6, &[([x, y - 6., z + 66.], 14.5), ([x, y + 6., z + 66.], 14.5)], GOLD);
            c
        }
        Class::Support => {
            let c = Cut { fight: Fight::Staff, wide: 20., limb: 6.4, torso: CREAM, arms: main, hands: SKIN, legs: CREAM, boots: GOLD, belt: main };
            body(&mut s, &c);
            robe(&mut s, 21., 34., CREAM, main);
            // a skirt of petals
            s.on(HIPS);
            for k in 0..6 {
                s.placed([0., 97., 0.], [0., k as f32 * 60. + 30., 0.], |s| {
                    s.plate(
                        &[[-9., 0., 11.], [9., 0., 11.], [15., -30., 25.], [0., -44., 30.], [-15., -30., 25.]],
                        [0., 1., 2.5],
                        if k % 2 == 0 { main } else { light },
                    )
                });
            }
            head(&mut s, SKIN);
            s.on(HEAD).stack([0., 0., -1.], 8, &[(148., 15., 9., -11.), (170., 19.5, 18., -2.), (187., 14., 14., -1.), (192., 5., 5., -2.)], CREAM);
            s.ball([0., 194., -12.], [9., 9., 9.], 6, 0., 0, CREAM);
            // the halo
            for k in 0..10 {
                let at = |k: usize| {
                    let (a, b) = (k as f32 / 10. * std::f32::consts::TAU).sin_cos();
                    [a * 25., 207., b * 25. - 2.]
                };
                s.tube(4, &[(at(k), 2.8), (at(k + 1), 2.8)], shine);
            }
            // little wings
            s.on(CLOTH);
            for (_, k) in SIDES {
                s.plate(
                    &[[k * 5., 134., -17.], [k * 34., 158., -30.], [k * 48., 150., -34.], [k * 36., 128., -29.], [k * 13., 112., -21.]],
                    [0., 0., 4.],
                    light,
                );
                s.plate(&[[k * 6., 122., -18.], [k * 30., 124., -28.], [k * 26., 104., -26.], [k * 11., 104., -20.]], [0., 0., 4.], main);
            }
            s.on(FORE[1]);
            let [x, y, z] = fist(&c, true);
            s.tube(5, &[([x, y, z - 14.], 2.4), ([x, y, z + 42.], 2.4)], GOLD);
            for k in 0..5 {
                s.placed([x, y, z + 52.], [0., 0., k as f32 * 72.], |s| s.plate(&[[-4.5, 4., 0.], [0., 19., 0.], [4.5, 4., 0.]], [0., 0., 5.], GOLD));
            }
            s.ball([x, y, z + 52.], [8., 8., 8.], 7, 0., 0, shine);
            c
        }
    };
    let mut rig = Rig::new(bones(c.wide));
    moves(&mut rig, c.fight, false);
    let scale = if class == Class::Support {
        0.9
    } else if class == Class::Tank {
        1.06
    } else {
        1.
    };
    Figure { rig, shape: s, scale, size: [62., 190., 100.] }
}
impl Shape {
    fn placed_gem(&mut self, at: V, colour: Colour) {
        self.stack(at, 6, &[(-7., 5., 5., 0.), (0., 13., 13., 0.)], colour);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Minion {
    Melee,
    Caster,
    Super,
}
pub fn minion(kind: Minion, red: bool) -> Figure {
    let [main, deep, light, shine] = team(red);
    let mut s = Shape::default();
    let c = match kind {
        Minion::Melee => {
            let c = Cut { fight: Fight::Shield, wide: 34., limb: 11., torso: main, arms: DARK, hands: STEEL, legs: DARK, boots: deep, belt: LEATHER };
            body(&mut s, &c);
            // all helmet
            s.on(HEAD).stack([0., 0., 2.], 8, &[(142., 27., 25., 0.), (160., 33., 31., 0.), (184., 27., 26., 0.), (198., 9., 9., 0.)], main);
            s.stack([0., 0., 2.], 8, &[(150., 32., 30., 0.), (157., 34., 32., 0.)], STEEL);
            s.block([0., 167., 29.], [19., 4., 6.], 1., shine);
            s.plate(&[[0., 194., 24.], [0., 218., 6.], [0., 210., -30.], [0., 176., -30.]], [7., 0., 0.], light);
            let [x, y, _] = fist(&c, false);
            s.on(FORE[0]).stack([x, y - 10., 0.], 8, &[(-5., 12., 12., 0.), (0., 34., 34., 0.), (5., 34., 34., 0.)], main);
            s.stack([x, y - 10., 0.], 8, &[(-9., 5., 5., 0.), (-3., 14., 14., 0.)], STEEL);
            let [x, y, z] = fist(&c, true);
            s.on(FORE[1]).tube(5, &[([x, y, z - 14.], 4.), ([x, y, z + 46.], 4.)], WOOD);
            s.ball([x, y, z + 54.], [17., 17., 17.], 6, 0.2, 3, STEEL);
            c
        }
        Minion::Caster => {
            let c = Cut { fight: Fight::Staff, wide: 27., limb: 9., torso: main, arms: main, hands: DARK, legs: main, boots: DARK, belt: GOLD };
            body(&mut s, &c);
            robe(&mut s, 33., 8., main, deep);
            // a deep hood with two lights in it
            s.on(HEAD).ball([0., 166., 5.], [20., 21., 19.], 8, 0., 0, DARK);
            for (_, k) in SIDES {
                s.block([k * 9., 166., 26.], [4.5, 3.5, 2.], 1., shine);
            }
            s.stack([0., 0., -5.], 8, &[(140., 33., 27., 0.), (166., 31., 26., -2.), (190., 21., 21., -3.), (212., 4., 4., -20.)], main);
            s.stack([0., 0., -1.], 8, &[(138., 38., 33., 0.), (146., 33., 29., 0.)], deep);
            s.on(FORE[1]);
            let [x, y, z] = staff(&mut s, fist(&c, true), 74., WOOD);
            s.placed([x, y, z + 14.], [90., 0., 0.], |s| s.gem([0.; 3], 13., 24., 16., 5, shine));
            c
        }
        Minion::Super => {
            let c = Cut { fight: Fight::Fists, wide: 42., limb: 15., torso: main, arms: STEEL, hands: main, legs: DARK, boots: STEEL, belt: GOLD };
            body(&mut s, &c);
            s.on(CHEST).stack([0., 0., 0.], 8, &[(98., 34., 28., 0.), (124., 47., 36., 2.), (144., 42., 32., 0.), (152., 20., 18., 0.)], main);
            s.gem([0., 124., 34.], 13., 15., 15., 6, shine);
            s.on(HEAD).stack([0., 0., 6.], 8, &[(142., 16., 16., 0.), (160., 19., 19., 0.), (178., 12., 13., 0.)], STEEL);
            s.block([0., 160., 24.], [12., 3.5, 3.], 1., shine);
            s.plate(&[[0., 176., 22.], [0., 202., 0.], [0., 172., -16.]], [6., 0., 0.], light);
            shoulders(&mut s, &c, 28., main, GOLD);
            for (i, k) in SIDES {
                let x = k * (c.wide + 5.);
                s.on(ARM[i]).gem([x + k * 4., 156., 0.], 8., 26., 6., 5, STEEL);
                s.on(FORE[i]).block([x, 78., 2.], [18., 18., 20.], 0.8, main);
                s.block([x, 72., 2.], [20., 5., 22.], 1., GOLD);
            }
            c
        }
    };
    let mut rig = Rig::new(bones(c.wide));
    moves(&mut rig, c.fight, kind == Minion::Super);
    let scale = [0.52, 0.5, 0.82][kind as usize];
    Figure { rig, shape: s, scale, size: [62., 200., 100. / scale * if kind == Minion::Super { 1.1 } else { 0.62 }] }
}

/// A giant of rock: `skin` its stone, `deep` between the stones, `shine` what glows. `spikes`: branches of flame instead of round shoulders.
pub fn giant([skin, deep, shine]: [Colour; 3], spikes: bool, scale: f32) -> Figure {
    let mut s = Shape::default();
    let wide = 46.;
    s.on(HIPS).ball([0., 84., 0.], [30., 18., 23.], 7, 0.15, 5, deep);
    s.on(CHEST).ball([0., 124., 2.], [46., 34., 34.], 9, 0.22, 1, skin);
    s.ball([0., 142., -8.], [40., 24., 30.], 8, 0.25, 9, skin);
    s.gem([0., 122., 36.], 12., 18., 18., 6, shine);
    s.on(HEAD).ball([0., 156., 18.], [19., 17., 18.], 7, 0.15, 2, deep);
    for (_, k) in SIDES {
        s.block([k * 7.5, 158., 35.], [4.2, 3., 2.4], 1., shine);
    }
    for (i, k) in SIDES {
        let x = k * (wide + 5.);
        s.on(ARM[i]).ball([x, 138., 0.], [25., 23., 25.], 7, 0.25, 11 + i as u32, skin);
        if spikes {
            for (a, z, h) in [(0.3, 4., 40.), (0.75, -9., 32.), (0.95, 9., 25.)] {
                s.tube(5, &[([x, 148., z * 0.6], 9.), ([x + k * a * 20., 150. + h, z * 1.6], 1.)], shine);
            }
        } else {
            s.gem([x + k * 5., 158., 0.], 9., 24., 8., 5, shine);
            s.gem([x - k * 9., 158., -7.], 7., 16., 8., 5, shine);
        }
        s.tube(6, &[([x, 132., 0.], 13.), ([x, 106., 0.], 12.)], deep);
        s.on(FORE[i]).ball([x, 92., 0.], [19., 24., 19.], 7, 0.2, 21 + i as u32, skin);
        s.ball([x, 68., 3.], [21., 17., 22.], 7, 0.2, 31 + i as u32, skin);
        s.on(LEG[i]).tube(6, &[([k * 17., 86., 0.], 18.), ([k * 17., 42., 0.], 14.)], deep);
        s.on(SHIN[i]).ball([k * 17., 24., 0.], [19., 25., 20.], 7, 0.2, 41 + i as u32, skin);
    }
    let mut b = bones(wide);
    for i in 0..2 {
        b[LEG[i]].2[0] *= 17. / 13.;
        b[SHIN[i]].2[0] *= 17. / 13.;
    }
    let mut rig = Rig::new(b);
    moves(&mut rig, Fight::Fists, true);
    Figure { rig, shape: s, scale, size: [80., 185., 115.] }
}
