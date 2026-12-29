//! Why nothing is heard, in one sentence for the player.

/// What the trainer knows of its sounds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sounds {
    /// The files are here. None: it is still looking.
    pub there: Option<bool>,
    /// Some could not be read.
    pub unread: bool,
    /// The browser does not let it sound, although there was a click.
    pub asleep: bool,
}
/// Empty: it is heard, or they turned it off themselves (`chosen` is 0).
pub fn why_silent(s: Sounds, chosen: f64) -> &'static str {
    match s {
        _ if chosen <= 0. => "",
        Sounds { there: Some(false), .. } => "Not downloaded yet. They come with the update on the Review page.",
        Sounds { asleep: true, .. } => "The sound did not start. Click once more.",
        Sounds { unread: true, .. } => "Some sounds could not be read.",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_says_why_nothing_is_heard() {
        let here = Sounds { there: Some(true), ..Default::default() };
        assert_eq!([why_silent(here, 1.), why_silent(Sounds::default(), 1.)], [""; 2]);
        let bad = Sounds { unread: true, ..here };
        assert!(why_silent(bad, 1.).starts_with("Some sounds"));
        assert!(why_silent(Sounds { asleep: true, ..bad }, 1.).starts_with("The sound did not start"));
        let none = Sounds { there: Some(false), asleep: true, unread: true };
        assert!(why_silent(none, 1.).starts_with("Not downloaded"));
        assert_eq!(why_silent(none, 0.), "", "off says so itself");
    }
}
