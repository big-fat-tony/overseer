//! What was counted of many laners, each with a name: shares and rates, and how something is spread.
/// Of one laner: so much of so much.
pub type Part = (f64, f64);

#[derive(Clone, Debug, PartialEq)]
pub enum Number {
    /// The sum of the first over the sum of the second, and how that differs between laners.
    Rate(Vec<Part>),
    /// Single values of all laners.
    Spread(Vec<f64>),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Numbers {
    /// In the order in which they were first asked for.
    pub all: Vec<(String, Number)>,
}
impl Numbers {
    fn of(&mut self, name: &str, new: Number) -> &mut Number {
        let i = self.all.iter().position(|x| x.0 == name).unwrap_or_else(|| {
            self.all.push((name.into(), new));
            self.all.len() - 1
        });
        &mut self.all[i].1
    }
    pub fn rate(&mut self, name: &str, much: f64, of: f64) {
        if let Number::Rate(v) = self.of(name, Number::Rate(vec![])) {
            v.push((much, of));
        }
    }
    pub fn value(&mut self, name: &str, x: f64) {
        if let Number::Spread(v) = self.of(name, Number::Spread(vec![])) {
            v.push(x);
        }
    }
    pub fn values(&mut self, name: &str, x: impl IntoIterator<Item = f64>) {
        if let Number::Spread(v) = self.of(name, Number::Spread(vec![])) {
            v.extend(x);
        }
    }
    pub fn add(&mut self, other: Numbers) {
        for (name, n) in other.all {
            match (self.of(&name, if let Number::Rate(_) = n { Number::Rate(vec![]) } else { Number::Spread(vec![]) }), n) {
                (Number::Rate(a), Number::Rate(b)) => a.extend(b),
                (Number::Spread(a), Number::Spread(b)) => a.extend(b),
                _ => {}
            }
        }
    }
    pub fn get(&self, name: &str) -> Option<&Number> {
        self.all.iter().find(|x| x.0 == name).map(|x| &x.1)
    }
}
impl Number {
    /// The value below which so much of all lies.
    pub fn below(&self, share: f64) -> Option<f64> {
        match self {
            Number::Spread(v) if !v.is_empty() => Some(at(&sorted(v.clone()), share)),
            _ => None,
        }
    }
    /// Low, middle, high, and of how many: a quarter of the laners (or values) lie below the first and above the last.
    pub fn told(&self) -> Option<[f64; 4]> {
        match self {
            Number::Spread(v) => {
                let v = sorted(v.clone());
                (!v.is_empty()).then(|| [at(&v, 0.25), at(&v, 0.5), at(&v, 0.75), v.len() as f64])
            }
            Number::Rate(v) => {
                let all = v.iter().fold((0., 0.), |a, b| (a.0 + b.0, a.1 + b.1));
                let each = sorted(v.iter().filter(|p| p.1 > 0.).map(|p| p.0 / p.1).collect());
                (all.1 > 0.).then(|| [at(&each, 0.25), all.0 / all.1, at(&each, 0.75), each.len() as f64])
            }
        }
    }
}
fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v
}
fn at(sorted: &[f64], share: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * share).round() as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_rate_is_of_all_together() {
        let mut n = Numbers::default();
        n.rate("x", 1., 1.);
        n.rate("x", 0., 9.);
        n.rate("x", 0., 0.);
        assert_eq!(n.get("x").unwrap().told(), Some([0., 0.1, 1., 2.]));
        n.rate("y", 0., 0.);
        assert_eq!((n.get("y").unwrap().told(), n.get("z")), (None, None));
    }
    #[test]
    fn more_laners_are_put_to_the_others() {
        let (mut a, mut b) = (Numbers::default(), Numbers::default());
        a.values("x", [1., 2.]);
        b.value("x", 3.);
        b.rate("y", 1., 2.);
        a.add(b);
        assert_eq!(a.get("x").unwrap().told(), Some([2., 2., 3., 3.]));
        assert_eq!(a.get("y"), Some(&Number::Rate(vec![(1., 2.)])));
    }
}
