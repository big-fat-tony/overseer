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
    /// `old` is gone; whoever had turned it on has `new` on.
    pub fn moved(mut self, old: &str, new: &str) -> Switches {
        if self.0.remove(old) == Some(true) {
            self.0.entry(new.into()).or_insert(true);
        }
        self
    }
    /// `usual`: on until somebody says otherwise.
    pub fn on(&self, id: &str, usual: bool) -> bool {
        self.0.get(id).copied().unwrap_or(usual)
    }
    pub fn toggle(&mut self, id: &str, usual: bool) {
        self.set(id, usual, !self.on(id, usual));
    }
    pub fn set(&mut self, id: &str, usual: bool, on: bool) {
        if on == usual {
            self.0.remove(id);
        } else {
            self.0.insert(id.into(), on);
        }
    }
    /// All of these off: (id, on until somebody says otherwise). Others stay as they are.
    pub fn all_off(&mut self, these: impl IntoIterator<Item = (&'static str, bool)>) {
        these.into_iter().for_each(|(id, usual)| self.set(id, usual, false));
    }
    /// And as they were before anybody touched them.
    pub fn as_usual(&mut self, these: impl IntoIterator<Item = (&'static str, bool)>) {
        these.into_iter().for_each(|(id, usual)| self.set(id, usual, usual));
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
    fn all_off_and_back_to_usual_leave_the_others_alone() {
        const THESE: [(&str, bool); 3] = [("reach", true), ("dodge", true), ("count", false)];
        let mut s = Switches::parse("count:1 dodge:0 camera:0");
        s.all_off(THESE);
        assert!(THESE.iter().all(|(id, usual)| !s.on(id, *usual)));
        assert_eq!(Switches::parse(&s.words()), s, "it is kept");
        s.as_usual(THESE);
        assert!(THESE.iter().all(|(id, usual)| s.on(id, *usual) == *usual));
        assert_eq!(s.words(), "camera:0");
    }
    #[test]
    fn a_choice_moves_to_the_new_switch() {
        assert_eq!(Switches::parse("above:1 reach:1").moved("above", "above-own").words(), "above-own:1 reach:1");
        assert_eq!(Switches::parse("above:1 above-own:0").moved("above", "above-own").words(), "above-own:0");
        assert_eq!(Switches::parse("reach:1").moved("above", "above-own").words(), "reach:1");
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
