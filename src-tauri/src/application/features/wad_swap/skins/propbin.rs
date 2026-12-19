//! League PROP (property bin) v3 files, as far as the skin rules need them (Rose's
//! injection/wadalign/propbin.py): object blobs are kept byte for byte.

use anyhow::{bail, Result};

pub const PROP_MAGIC: &[u8; 4] = b"PROP";
pub const VERSION: u32 = 3;
const STRING_TYPE: u8 = 16;
const DUMMY_CLASS_HASH: u32 = 0x45CD_899F;
const DUMMY_FIELD_HASH: u32 = 0xECF1_C6BC;
const DUMMY_PATH_BASE: u32 = 0x7F9A_0001;
pub const DUMMY_STRING_MAX: usize = 65_500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropBin {
    pub version: u32,
    pub dependencies: Vec<Vec<u8>>,
    pub classes: Vec<u32>,
    /// Path hash + u16 property count + raw property bytes.
    pub objects: Vec<Vec<u8>>,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Bytes added per dummy object, its class hash included.
pub fn dummy_entry_cost(string_len: usize) -> usize {
    4 + 4 + 4 + 2 + 5 + 2 + string_len
}

impl PropBin {
    pub fn parse(data: &[u8]) -> Result<PropBin> {
        if data.len() < 12 || &data[..4] != PROP_MAGIC {
            bail!("not a PROP file");
        }
        let version = u32_at(data, 4);
        if version != VERSION {
            bail!("unsupported PROP version {version}");
        }
        let dep_count = u32_at(data, 8) as usize;
        let mut pos = 12;
        let mut dependencies = Vec::new();
        for _ in 0..dep_count {
            if pos + 2 > data.len() {
                bail!("truncated dependency length");
            }
            let n = u16_at(data, pos) as usize;
            pos += 2;
            if pos + n > data.len() {
                bail!("truncated dependency string");
            }
            dependencies.push(data[pos..pos + n].to_vec());
            pos += n;
        }
        if pos + 4 > data.len() {
            bail!("truncated object count");
        }
        let count = u32_at(data, pos) as usize;
        pos += 4;
        if count > 100_000 {
            bail!("implausible object count {count}");
        }
        if pos + 4 * count > data.len() {
            bail!("truncated class hash table");
        }
        let classes = (0..count).map(|i| u32_at(data, pos + 4 * i)).collect();
        pos += 4 * count;
        let mut objects = Vec::with_capacity(count);
        for index in 0..count {
            if pos + 4 > data.len() {
                bail!("truncated object {index} size");
            }
            let size = u32_at(data, pos) as usize;
            pos += 4;
            if size < 6 || pos + size > data.len() {
                bail!("object {index} size {size} does not fit");
            }
            let blob = &data[pos..pos + size];
            if u16_at(blob, 4) > 10_000 {
                bail!("object {index} has an implausible property count");
            }
            objects.push(blob.to_vec());
            pos += size;
        }
        if pos != data.len() {
            bail!("{} trailing bytes after the last object", data.len() - pos);
        }
        Ok(PropBin {
            version,
            dependencies,
            classes,
            objects,
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        if self.classes.len() != self.objects.len() {
            bail!("class/object count mismatch");
        }
        let mut out = PROP_MAGIC.to_vec();
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&(self.dependencies.len() as u32).to_le_bytes());
        for dep in &self.dependencies {
            out.extend_from_slice(&(dep.len() as u16).to_le_bytes());
            out.extend_from_slice(dep);
        }
        out.extend_from_slice(&(self.classes.len() as u32).to_le_bytes());
        for c in &self.classes {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for blob in &self.objects {
            out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
            out.extend_from_slice(blob);
        }
        Ok(out)
    }

    pub fn object_path(&self, index: usize) -> u32 {
        u32_at(&self.objects[index], 0)
    }

    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    /// One more object holding a single string of `string_len` bytes: padding that loads as a
    /// harmless object of its own.
    pub fn append_dummy(&mut self, string_len: usize, path_index: u32) -> Result<()> {
        if string_len > DUMMY_STRING_MAX {
            bail!("dummy string length {string_len} out of range");
        }
        let path_hash = DUMMY_PATH_BASE + path_index;
        if (0..self.objects.len()).any(|i| self.object_path(i) == path_hash) {
            bail!("dummy path hash {path_hash:#010x} already exists");
        }
        let mut blob = Vec::with_capacity(13 + string_len);
        blob.extend_from_slice(&path_hash.to_le_bytes());
        blob.extend_from_slice(&1u16.to_le_bytes());
        blob.extend_from_slice(&DUMMY_FIELD_HASH.to_le_bytes());
        blob.push(STRING_TYPE);
        blob.extend_from_slice(&(string_len as u16).to_le_bytes());
        blob.extend(std::iter::repeat_n(b'a', string_len));
        self.objects.push(blob);
        self.classes.push(DUMMY_CLASS_HASH);
        Ok(())
    }
}
