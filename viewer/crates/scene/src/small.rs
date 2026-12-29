//! The pictures of the small map in the corner: its ground and the marks on it. A pack may lack them; then the viewer draws its own.
use crate::Stored;
use serde::{Deserialize, Serialize};

/// The file, in the pack.
pub const SMALL: &str = "minimap";
/// The picture of the ground; the names of the marks are in `ovr_player::small`.
pub const GROUND: &str = "ground";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SmallMap {
    pub patch: String,
    /// The ground's picture shows this much of the map from its south west corner on, in map units.
    pub reaches: [f32; 2],
    pub marks: Vec<Mark>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub name: String,
    /// How large it is on a small map of full size, and at least on one that is drawn smaller: see `ovr_player::small::size`.
    pub size: f32,
    pub least: f32,
    /// Grey ones take the colour of their side.
    pub grey: bool,
    #[serde(with = "serde_bytes")]
    pub png: Vec<u8>,
}
impl Stored for SmallMap {
    const VERSION: u32 = 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{from_bytes, to_bytes};

    #[test]
    fn it_comes_back_as_it_was_written() {
        let mark = Mark { name: GROUND.into(), size: 1., least: 0.5, grey: true, png: vec![1, 2, 3] };
        let m = SmallMap { patch: "16.24".into(), reaches: [100., 100.], marks: vec![mark] };
        assert_eq!(from_bytes::<SmallMap>(&to_bytes(&m)).unwrap(), m);
    }
}
