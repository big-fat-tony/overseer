//! Which helpers are on. Only what differs from the start is kept, so that a new default reaches everybody who never touched that switch.
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switches(BTreeMap<String, bool>);
impl Switches {
    /// "dodge:0 reach:1"
    pub fn parse(s: &str) -> Switches {
        Switches(s.split(' ').filter_map(|w| w.split_once(':')).map(|(k, v)| (k.to_string(), v == "1")).collect())
    }
    pub fn words(&self) -> String {
        self.0.iter().map(|(k, v)| format!("{k}:{}", *v as u8)).collect::<Vec<_>>().join(" ")
    }
    /// `usual`: on until somebody says otherwise.
    pub fn on(&self, id: &str, usual: bool) -> bool {
        self.0.get(id).copied().unwrap_or(usual)
    }
    pub fn toggle(&mut self, id: &str, usual: bool) {
        let on = !self.on(id, usual);
        if on == usual {
            self.0.remove(id);
        } else {
            self.0.insert(id.into(), on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_differs_is_kept() {
        let mut s = Switches::parse("reach:1 gone:0 broken");
        assert_eq!((s.on("reach", false), s.on("gone", true), s.on("new", true)), (true, false, true));
        assert_eq!(s.words(), "gone:0 reach:1");
        s.toggle("reach", false);
        s.toggle("new", true);
        assert_eq!(s.words(), "gone:0 new:0");
    }
    #[test]
    fn a_choice_outlives_a_new_start() {
        // one who had turned `free` on and `dodge` off, before `free` and `reach` were on from the start
        let mut s = Switches::default();
        s.toggle("free", false);
        s.toggle("dodge", true);
        let mut s = Switches::parse(&s.words());
        assert_eq!([("free", true), ("dodge", true), ("reach", true)].map(|(id, usual)| s.on(id, usual)), [true, false, true]);
        // and off is off from now on
        s.toggle("free", true);
        s.toggle("reach", true);
        let s = Switches::parse(&s.words());
        assert_eq!([s.on("free", true), s.on("reach", true)], [false, false]);
    }
}
