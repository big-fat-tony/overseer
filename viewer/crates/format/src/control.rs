//! The words for crowd control in `Champion::control`, as the decoder writes them.

/// All of them, and whether it holds a champion: they cannot walk where they want.
pub const CONTROL: [(&str, bool); 18] = [
    ("stun", true),
    ("silence", false),
    ("taunt", true),
    ("berserk", true),
    ("polymorph", true),
    ("slow", false),
    ("root", true),
    ("near sight", false),
    ("fear", true),
    ("charm", true),
    ("suppression", true),
    ("blind", false),
    ("flee", true),
    ("knock up", true),
    ("knock back", true),
    ("disarm", false),
    ("grounded", false),
    ("asleep", true),
];
pub fn holds(word: &str) -> bool {
    CONTROL.contains(&(word, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// (The page once waited for "suppress" and "sleep", which nobody writes.)
    #[test]
    fn a_suppression_and_a_sleep_hold_and_a_slow_does_not() {
        assert_eq!(["suppression", "asleep", "berserk", "slow", "silence", "suppress"].map(holds), [true, true, true, false, false, false]);
    }
}
