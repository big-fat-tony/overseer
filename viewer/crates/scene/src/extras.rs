//! Files that are not fetched with the rest of the pack but only when they are needed. A list of them comes with the pack.
use crate::Stored;
use serde::{Deserialize, Serialize};

/// The file of the list of sounds, in the pack.
pub const SOUNDS: &str = "sounds";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Extras {
    pub patch: String,
    /// Name in the pack, with its ending ("sound/ashe.ova"), and the SHA-256 of the file.
    pub all: Vec<(String, String)>,
}
impl Extras {
    /// The hash that this file has to have.
    pub fn hash(&self, file: &str) -> Option<&str> {
        self.all.iter().find(|f| f.0 == file).map(|f| &*f.1)
    }
}
impl Stored for Extras {
    const VERSION: u32 = 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{from_bytes, to_bytes};

    #[test]
    fn the_list_comes_back_as_it_was_written() {
        let list = Extras { patch: "16.24".into(), all: vec![("sound/ashe.ova".into(), "ab".into()), ("sound/flash.ova".into(), "cd".into())] };
        let read = from_bytes::<Extras>(&to_bytes(&list)).unwrap();
        assert_eq!((read.hash("sound/flash.ova"), read.hash("sound/lux.ova")), (Some("cd"), None));
        assert_eq!(read, list);
    }
    #[test]
    fn another_version_is_refused() {
        let mut b = to_bytes(&Extras::default());
        b[4] += 1;
        assert!(from_bytes::<Extras>(&b).is_err());
    }
}
