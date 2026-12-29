//! Chromas: other colours of a skin. A file of one has only what is not as in the skin it belongs to, and lies over that skin's model.
use crate::{Material, Model, Part, Stored, Texture};
use serde::{Deserialize, Serialize};

/// The file of the list, in the pack.
pub const CHROMAS: &str = "chromas";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Chromas {
    pub patch: String,
    /// By champion and skin.
    pub all: Vec<Listed>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    /// As in the index: "ashe".
    pub champion: String,
    pub skin: u32,
    /// The skin it is another colour of.
    pub of: u32,
    /// Its file in the pack, without the ending: "chroma/ashe_24".
    pub file: String,
    /// SHA-256 of that file.
    pub hash: String,
}
impl Chromas {
    pub fn find(&self, champion: &str, skin: u32) -> Option<&Listed> {
        self.all.iter().find(|c| c.skin == skin && c.champion.eq_ignore_ascii_case(champion))
    }
    /// The list as lines of text: the patch, then of each chroma its champion, its number, that of its skin, and the hash.
    pub fn text(&self) -> String {
        let one = |c: &Listed| format!("{} {} {} {}\n", c.champion, c.skin, c.of, c.hash);
        format!("{}\n", self.patch) + &self.all.iter().map(one).collect::<String>()
    }
    /// None: not such a text.
    pub fn of_text(text: &str) -> Option<Chromas> {
        let mut lines = text.lines();
        let patch = lines.next()?.to_string();
        let one = |l: &str| {
            let [champion, skin, of, hash] = l.split(' ').collect::<Vec<_>>().try_into().ok()?;
            let (skin, of) = (skin.parse().ok()?, of.parse().ok()?);
            Some(Listed { champion: champion.into(), skin, of, file: chroma_file(champion, skin), hash: hash.into() })
        };
        Some(Chromas { patch, all: lines.map(one).collect::<Option<_>>()? })
    }
}
impl Stored for Chromas {
    const VERSION: u32 = 1;
}
/// Where the file of a chroma is.
pub fn chroma_file(champion: &str, skin: u32) -> String {
    format!("chroma/{}_{skin}", champion.to_lowercase())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Picture {
    /// That of the skin, by its number there.
    Same(u32),
    Own(Texture),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chroma {
    pub name: String,
    pub skin: u32,
    pub of: u32,
    /// The body it was made for, see [`body`].
    body: u64,
    parts: Vec<Part>,
    materials: Vec<Material>,
    textures: Vec<Picture>,
}
impl Stored for Chroma {
    const VERSION: u32 = 1;
}
/// Tells one body from another: its corners and triangles.
fn body(m: &Model) -> u64 {
    m.vertices.iter().chain(&m.indices).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}
impl Chroma {
    /// What is not as in the skin. Err: more than its colours is not.
    pub fn new(chroma: &Model, skin: &Model) -> Result<Chroma, String> {
        let one = |t: &Texture| skin.textures.iter().position(|s| s == t).map_or_else(|| Picture::Own(t.clone()), |i| Picture::Same(i as u32));
        let c = Chroma {
            name: chroma.name.clone(),
            skin: chroma.skin,
            of: skin.skin,
            body: body(skin),
            parts: chroma.parts.clone(),
            materials: chroma.materials.clone(),
            textures: chroma.textures.iter().map(one).collect(),
        };
        if c.clone().over(skin.clone())? == *chroma {
            Ok(c)
        } else {
            Err(format!("skin {} is more than skin {} in other colours", c.skin, c.of))
        }
    }
    /// The skin in these colours. Err: it is not the one that this was made for.
    pub fn over(self, mut m: Model) -> Result<Model, String> {
        if m.name != self.name || m.skin != self.of || body(&m) != self.body {
            return Err(format!("made for another model of {} {}", self.name, self.of));
        }
        let had = std::mem::take(&mut m.textures);
        let mut textures: Vec<Texture> = vec![];
        for (n, p) in self.textures.into_iter().enumerate() {
            textures.push(match p {
                Picture::Own(t) => t,
                Picture::Same(i) => had.get(i as usize).cloned().ok_or(format!("its picture {n} is not there"))?,
            });
        }
        // (a number that leads nowhere would be found only on the graphics card)
        let there = |i: Option<u32>| i.is_none_or(|i| (i as usize) < textures.len());
        let whole = self.materials.iter().all(|x| there(x.texture) && there(x.glow))
            && self.parts.iter().all(|p| (p.material as usize) < self.materials.len() && (p.first as usize + p.count as usize) * 2 <= m.indices.len())
            // (clips hide and show parts by their numbers)
            && m.clips.iter().flat_map(|c| &c.parts).all(|p| (p.2 as usize) < self.parts.len());
        if !whole {
            return Err("its parts do not fit".into());
        }
        Ok(Model { skin: self.skin, parts: self.parts, materials: self.materials, textures, ..m })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{from_bytes, to_bytes, Pixels};

    fn picture(b: u8) -> Texture {
        Texture { width: 1, height: 1, pixels: Pixels::Rgba8, levels: 1, data: vec![b; 4] }
    }
    fn model(skin: u32, pictures: &[u8]) -> Model {
        let part = |i: u32| Part { name: format!("p{i}"), material: i, first: 3 * i, count: 3, hidden: false };
        let material = |i: u32| Material { texture: Some(i), ..Default::default() };
        Model {
            name: "Ashe".into(),
            skin,
            vertices: vec![7; 28],
            indices: vec![0; 12],
            parts: vec![part(0), part(1)],
            materials: vec![material(0), material(1)],
            textures: pictures.iter().map(|b| picture(*b)).collect(),
            ..Default::default()
        }
    }
    #[test]
    fn the_list_comes_back_from_its_text() {
        let one = |skin| Listed { champion: "ashe".into(), skin, of: 23, file: chroma_file("ashe", skin), hash: "ab".into() };
        let list = Chromas { patch: "16.24".into(), all: vec![one(24), one(25)] };
        assert_eq!(list.text(), "16.24\nashe 24 23 ab\nashe 25 23 ab\n");
        assert_eq!(Chromas::of_text(&list.text()), Some(list));
        for no in ["", "16.24\nashe 24 ab", "16.24\nashe x 23 ab"] {
            assert_eq!(Chromas::of_text(no), None, "{no}");
        }
    }
    #[test]
    fn a_chroma_over_its_skin_is_the_chroma() {
        let (skin, mut other) = (model(23, &[1, 2]), model(24, &[1, 9]));
        other.materials[1].tint = [0.5, 1., 1., 1.];
        let b = to_bytes(&Chroma::new(&other, &skin).unwrap());
        assert_eq!(from_bytes::<Chroma>(&b).unwrap().over(skin.clone()).unwrap(), other);
        // the picture they share is not in the file
        assert!(b.len() < to_bytes(&Chroma::new(&model(24, &[8, 9]), &skin).unwrap()).len());
    }
    #[test]
    fn the_same_picture_twice() {
        let (skin, other) = (model(23, &[1, 2]), model(24, &[2, 2]));
        assert_eq!(Chroma::new(&other, &skin).unwrap().over(skin).unwrap(), other);
    }
    #[test]
    fn it_fits_no_other_model() {
        let skin = model(23, &[1, 2]);
        let c = Chroma::new(&model(24, &[8, 9]), &skin).unwrap();
        let mut newer = skin.clone();
        newer.vertices[3] = 0;
        let mut jinx = skin.clone();
        jinx.name = "Jinx".into();
        for m in [newer, jinx, model(0, &[1, 2])] {
            assert!(c.clone().over(m).unwrap_err().contains("made for another model"));
        }
    }
    #[test]
    fn more_than_colours_is_no_chroma() {
        let skin = model(23, &[1, 2]);
        let mut other = model(24, &[8, 9]);
        other.scale = 2.;
        assert!(Chroma::new(&other, &skin).unwrap_err().contains("more than"));
    }
    #[test]
    fn a_part_that_a_clip_hides_cannot_be_missing() {
        let clip = crate::Clip { id: 1, name: None, play: crate::Play::Sequence(vec![]), loops: false, parts: vec![(0., 1., 1, false)] };
        let [skin, mut other] = [(23, 1), (24, 9)].map(|(n, b)| Model { clips: vec![clip.clone()], ..model(n, &[b, 2]) });
        assert!(Chroma::new(&other, &skin).is_ok());
        other.parts.pop();
        assert!(Chroma::new(&other, &skin).unwrap_err().contains("parts"));
    }
    #[test]
    fn numbers_that_lead_nowhere_are_refused() {
        let skin = model(23, &[1, 2]);
        let good = Chroma::new(&model(24, &[1, 9]), &skin).unwrap();
        let mut bad = [good.clone(), good.clone(), good.clone(), good];
        bad[0].textures[0] = Picture::Same(7);
        bad[1].materials[0].texture = Some(5);
        bad[2].parts[0].material = 5;
        bad[3].parts[0].first = u32::MAX;
        for c in bad {
            assert!(c.over(skin.clone()).is_err());
        }
    }
    #[test]
    fn of_another_version_both_are_refused() {
        let c = Chroma::new(&model(24, &[8, 9]), &model(23, &[1, 2])).unwrap();
        let (mut one, mut list) = (to_bytes(&c), to_bytes(&Chromas::default()));
        (one[4], list[4]) = (2, 2);
        assert!(from_bytes::<Chroma>(&one).unwrap_err().contains("version") && from_bytes::<Chromas>(&list).unwrap_err().contains("version"));
        assert!(from_bytes::<Chroma>(&to_bytes(&c)[..40]).is_err());
    }
    #[test]
    fn found_by_champion_and_number() {
        let one = Listed { champion: "ashe".into(), skin: 24, of: 23, file: chroma_file("Ashe", 24), hash: String::new() };
        let l = Chromas { all: vec![one.clone()], ..Default::default() };
        assert_eq!((l.find("Ashe", 24), l.find("ashe", 23), l.find("Jinx", 24), &*one.file), (Some(&one), None, None, "chroma/ashe_24"));
    }
}
