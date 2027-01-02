//! The player of a round that is counted: the same mind as the enemy's, so that both play as in the games, and who gets out of shots.
use ovr_train::Dice;
use ovr_train::farm::Farm;
use ovr_train::fight::Order;
use ovr_train::manner::{Style, manner};
use ovr_train::mind::{Act, Mind};
use ovr_train::stance::View;

/// A shot is seen after so long, in ms.
const SEES: f64 = 330.;
pub struct Hands {
    dice: Dice,
    mind: Mind,
    level: u32,
    /// Until then it goes on with what it does.
    busy: f64,
}
impl Hands {
    pub fn new(seed: u64, level: u32) -> Hands {
        let mut dice = Dice::new(seed);
        Hands { mind: Mind::new(0, &mut dice), dice, level, busy: 0. }
    }
    pub fn act(&mut self, g: &mut Farm) {
        let (now, me) = (g.now(), &g.fight.me);
        if !me.lives() || now < self.busy || me.winds(now) {
            return;
        }
        let at = me.walk.at;
        if let Some(l) = g.under.iter().find(|u| u.threat && now >= u.live.begins + SEES && now < u.live.ends).map(|u| u.live.clone()) {
            let (s, c) = l.turn().sin_cos();
            let k = if l.beside(at).0 >= 0. { 320. } else { -320. };
            g.go([at[0] + c * k, at[1] - s * k]);
            self.busy = now + 350.;
            return;
        }
        let Some(other) = &g.fight.foe else { return };
        let v = View { f: &g.fight, own: me, other };
        let order = match self.mind.acts(&v, &manner(self.level, Style::Typical), &[], &mut self.dice, &|_, _| true) {
            Some(Act::Goes(o)) if o != me.order => o,
            _ => return,
        };
        match order {
            Order::Go(p) | Order::Sweep(p) => g.go(p),
            Order::Attack(w) => g.attack(w),
            Order::Stand => g.stop(),
        }
    }
}
