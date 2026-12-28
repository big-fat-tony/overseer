//! A model unpacked bit by bit, so that a picture that is moving meanwhile does not wait for it. In the file one field follows the other, and
//! the pictures and animations of a list as well.
use crate::{Animation, Model, Packed, Stored, check};
use serde::de::DeserializeOwned;

pub struct Unpacking {
    bytes: Vec<u8>,
    at: usize,
    /// The field that comes next, and how many of its list are still to come if it is begun.
    field: usize,
    left: Option<usize>,
    model: Model,
}
impl Unpacking {
    pub fn new(bytes: Vec<u8>) -> Result<Unpacking, String> {
        let at = check(&bytes, <Model as Stored>::VERSION)?.start;
        Ok(Unpacking { bytes, at, field: 0, left: None, model: Model::default() })
    }
    /// Goes on for as long as `more` says so, at least one step. The model, once all of it is there.
    pub fn some(mut self, mut more: impl FnMut() -> bool) -> Result<Result<Model, Unpacking>, String> {
        loop {
            if self.step()? {
                return Ok(Ok(self.model));
            }
            if !more() {
                return Ok(Err(self));
            }
        }
    }
    fn take<T: DeserializeOwned>(&mut self) -> Result<T, String> {
        let (x, rest) = postcard::take_from_bytes(&self.bytes[self.at..]).map_err(|e| e.to_string())?;
        self.at = self.bytes.len() - rest.len();
        Ok(x)
    }
    /// The next one of a list; None after the last.
    fn one<T: DeserializeOwned>(&mut self) -> Result<Option<T>, String> {
        let left = match self.left {
            Some(n) => n,
            None => self.take()?,
        };
        self.left = left.checked_sub(1);
        self.left.map(|_| self.take()).transpose()
    }
    fn step(&mut self) -> Result<bool, String> {
        let raw = |b: serde_bytes::ByteBuf| b.into_vec();
        match self.field {
            0 => (self.model.patch, self.model.name, self.model.skin) = self.take()?,
            1 => self.model.vertices = raw(self.take()?),
            2 => self.model.indices = raw(self.take()?),
            3 => (self.model.parts, self.model.materials) = self.take()?,
            4 => {
                if let Some(x) = self.one()? {
                    self.model.textures.push(x);
                    return Ok(false);
                }
            }
            5 => self.model.skeleton = self.take()?,
            6 => self.model.clips = self.take()?,
            7 => {
                // (their tracks stay as they are)
                if let Some((frames, rate, adds, tracks)) = self.one()? {
                    let (packed, n) = Packed::take(&self.bytes[self.at..], tracks).ok_or("the file is cut off")?;
                    self.at += n;
                    self.model.animations.push(Animation { frames, rate, adds, tracks: vec![], packed });
                    return Ok(false);
                }
            }
            _ => {
                (self.model.scale, self.model.self_light, self.model.size) = self.take()?;
                return Ok(true);
            }
        }
        self.field += 1;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;
    fn some_model() -> Model {
        let track = Track { bone: 2, turn: vec![[1, 2, 3, 4]; 3], at: vec![[1., 2., 3.]], scale: vec![] };
        let picture = |n: u8| Texture { width: 4, height: 4, pixels: Pixels::Rgba8, levels: 1, data: vec![n; 64] };
        // (all fields by name: a new one has to be thought of here too)
        Model {
            patch: "1.2".into(),
            name: "Somebody".into(),
            skin: 300,
            vertices: vec![7; 280],
            indices: vec![9; 12],
            parts: vec![Part { name: "body".into(), material: 1, first: 0, count: 6, hidden: true }],
            materials: vec![Material::default(), Material { texture: Some(1), ..Default::default() }],
            textures: vec![picture(1), picture(2)],
            skeleton: Skeleton::default(),
            clips: vec![Clip { id: 5, name: Some("Run".into()), play: Play::Sequence(vec![1, 0]), loops: true, parts: vec![] }],
            animations: (1..4).map(|n| Animation { frames: n, rate: 30., adds: n == 2, tracks: vec![track.clone(); n as usize], ..Default::default() }).collect(),
            scale: 1.5,
            self_light: 0.25,
            size: Size { radius: 65., tall: 180., bar_height: 100. },
            found: Found::default(),
        }
    }
    #[test]
    fn bit_by_bit_is_the_same_as_at_once() {
        for m in [some_model(), Model::default()] {
            let same = |mut x: Model| {
                x.animations.iter_mut().for_each(Animation::unpack);
                x == m
            };
            let (mut u, mut times) = (Unpacking::new(to_bytes(&m)).unwrap(), 1);
            let got = loop {
                match u.some(|| false).unwrap() {
                    Ok(m) => break m,
                    Err(rest) => (u, times) = (rest, times + 1),
                }
            };
            assert!(same(got));
            assert!(times >= 9 + m.textures.len() + m.animations.len(), "{times} steps");
            assert!(Unpacking::new(to_bytes(&m)).unwrap().some(|| true).unwrap().is_ok_and(same));
        }
    }
    #[test]
    fn half_a_file_is_an_error() {
        let b = to_bytes(&some_model());
        assert!(Unpacking::new(b[..b.len() / 2].to_vec()).unwrap().some(|| true).is_err());
        assert!(Unpacking::new(vec![1; 50]).is_err());
    }
}
