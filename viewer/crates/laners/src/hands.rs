//! Somebody who plays a round so that the enemy has one to play against: takes last hits, attacks the enemy now and then, and gets out of shots.
use ovr_train::Dice;
use ovr_train::farm::Farm;
use ovr_train::fight::{FOE, Order, along, how_far};
use crate::trace::{At, far};

pub struct Hands {
    dice: Dice,
    /// Until then it goes on with what it does.
    busy: f64,
    /// It sees a shot after so long, in ms.
    sees: f64,
    spot: f64,
    side: f64,
    trades: f64,
}
impl Hands {
    pub fn new(seed: u64) -> Hands {
        Hands { dice: Dice::new(seed), busy: 0., sees: 330., spot: -600., side: 0., trades: 12_000. }
    }
    pub fn act(&mut self, g: &mut Farm) {
        let (now, f) = (g.now(), &g.fight);
        let me = &f.me;
        let at: At = me.walk.at;
        if !me.lives() || me.winds(now) {
            return;
        }
        if let Some(l) = g.under.iter().find(|u| u.threat && now >= u.live.begins + self.sees && now < u.live.ends).map(|u| u.live.clone()) {
            let (s, c) = l.turn().sin_cos();
            let k = if l.beside(at).0 >= 0. { 320. } else { -320. };
            g.go([at[0] + c * k, at[1] - s * k]);
            self.busy = now + 350.;
            return;
        }
        if now < self.busy {
            return;
        }
        let near = |w| f.whereabouts(w).is_some_and(|(p, wide)| far(p, at) < me.reach(wide) + 220.);
        let last = f.of(true).filter(|m| m.hp <= me.body.arm.ad * 1.05 && near(m.id)).min_by(|a, b| a.hp.total_cmp(&b.hp)).map(|m| m.id);
        if let Some(m) = last.filter(|_| me.rests(now) < 300.) {
            g.attack(m);
            return;
        }
        let hurt = me.hp < 0.35 * me.body.hp;
        if now > self.trades && me.rests(now) == 0. && !hurt && near(FOE) {
            self.trades = now + self.dice.between(4000., 14_000.);
            g.attack(FOE);
            return;
        }
        let more = f.of(true).count() as i32 - f.of(false).count() as i32;
        let pushes = f.of(true).filter(|m| more >= 2 && m.hp > 2.2 * me.body.arm.ad && f.whereabouts(m.id).is_some_and(|(p, w)| far(p, at) < me.reach(w))).map(|m| m.id).next();
        if let Some(m) = pushes.filter(|_| me.rests(now) == 0.) {
            g.attack(m);
            return;
        }
        if let (Order::Go(_), true) = (me.order, self.dice.roll() < 0.85) {
            return;
        }
        let front = f.of(true).map(|m| how_far(m.at(now))).fold(700., f64::min);
        let theirs = f.foe.as_ref().filter(|x| x.lives()).map_or(3000., |x| how_far(x.walk.at) - if hurt { 950. } else { 700. });
        self.spot = (front - 470.).min(theirs) + self.dice.between(-90., 90.);
        self.side = self.dice.between(-260., 260.);
        let (p, q) = (along(self.spot), along(self.spot + 10.));
        g.go([p[0] + (q[1] - p[1]) / 10. * self.side, p[1] - (q[0] - p[0]) / 10. * self.side]);
    }
}
