//! The properties of a PROP object, as byte spans: enough to read a struct's fields and put an
//! object back together with some of them changed.

/// A property: its name's hash, its type, and where it is (its name to its value's end).
#[derive(Debug, Clone)]
pub struct Field {
    pub name: u32,
    pub kind: u8,
    pub start: usize,
    pub end: usize,
}

impl Field {
    /// The whole property: name, type and value.
    pub fn bytes<'a>(&self, b: &'a [u8]) -> &'a [u8] {
        &b[self.start..self.end]
    }
    /// The value alone.
    pub fn value<'a>(&self, b: &'a [u8]) -> &'a [u8] {
        &b[self.start + 5..self.end]
    }
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// The length of a value of type `kind` at the start of `b`.
pub fn value_len(kind: u8, b: &[u8]) -> Option<usize> {
    let n = match kind {
        0 => 0,
        1 | 2 | 3 | 0x87 => 1,
        4 | 5 => 2,
        6 | 7 | 10 | 15 | 17 | 0x84 => 4,
        8 | 9 | 11 | 18 => 8,
        12 => 12,
        13 => 16,
        14 => 64,
        16 => 2 + u16::from_le_bytes(b.get(0..2)?.try_into().ok()?) as usize,
        0x80 | 0x81 => 5 + u32_at(b, 1)? as usize,
        0x82 | 0x83 => match u32_at(b, 0)? {
            0 => 4,
            _ => 8 + u32_at(b, 4)? as usize,
        },
        0x85 => {
            let inner = *b.first()?;
            match *b.get(1)? {
                0 => 2,
                _ => 2 + value_len(inner, b.get(2..)?)?,
            }
        }
        0x86 => 6 + u32_at(b, 2)? as usize,
        _ => return None,
    };
    (n <= b.len()).then_some(n)
}

/// `count` properties one after another from `at` in `b`.
pub fn fields_at(b: &[u8], mut at: usize, count: usize) -> Option<Vec<Field>> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let name = u32_at(b, at)?;
        let kind = *b.get(at + 4)?;
        let len = value_len(kind, b.get(at + 5..)?)?;
        out.push(Field {
            name,
            kind,
            start: at,
            end: at + 5 + len,
        });
        at += 5 + len;
    }
    Some(out)
}

/// The properties of an object (its bytes as `PropBin::objects` keeps them: path, count, ...).
pub fn object_fields(blob: &[u8]) -> Option<Vec<Field>> {
    let count = u16::from_le_bytes(blob.get(4..6)?.try_into().ok()?) as usize;
    let f = fields_at(blob, 6, count)?;
    (f.last().map_or(6, |l| l.end) == blob.len()).then_some(f)
}

/// A struct value's class and properties (offsets into `value`).
pub fn struct_fields(value: &[u8]) -> Option<(u32, Vec<Field>)> {
    let class = u32_at(value, 0)?;
    if class == 0 {
        return Some((0, Vec::new()));
    }
    let count = u16::from_le_bytes(value.get(8..10)?.try_into().ok()?) as usize;
    Some((class, fields_at(value, 10, count)?))
}

/// A struct value from its class and whole properties.
pub fn struct_value(class: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let body: usize = fields.iter().map(Vec::len).sum();
    let mut v = class.to_le_bytes().to_vec();
    v.extend_from_slice(&((2 + body) as u32).to_le_bytes());
    v.extend_from_slice(&(fields.len() as u16).to_le_bytes());
    for f in fields {
        v.extend_from_slice(f);
    }
    v
}

/// A whole property from its name, type and value.
pub fn field(name: u32, kind: u8, value: &[u8]) -> Vec<u8> {
    let mut f = name.to_le_bytes().to_vec();
    f.push(kind);
    f.extend_from_slice(value);
    f
}

/// An object from its path and whole properties.
pub fn object(path: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let mut o = path.to_le_bytes().to_vec();
    o.extend_from_slice(&(fields.len() as u16).to_le_bytes());
    for f in fields {
        o.extend_from_slice(f);
    }
    o
}

/// A `map[hash, link]` value from its pairs.
pub fn hash_link_map(pairs: &[(u32, u32)]) -> Vec<u8> {
    let mut v = vec![0x11, 0x84];
    v.extend_from_slice(&((4 + 8 * pairs.len()) as u32).to_le_bytes());
    v.extend_from_slice(&(pairs.len() as u32).to_le_bytes());
    for (k, l) in pairs {
        v.extend_from_slice(&k.to_le_bytes());
        v.extend_from_slice(&l.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_comes_apart_and_back_together() {
        let inner = vec![
            field(7, 6, &5i32.to_le_bytes()),
            field(8, 16, b"\x02\x00hi"),
        ];
        let s = struct_value(99, &inner);
        let list = {
            let mut v = vec![17u8];
            v.extend_from_slice(&12u32.to_le_bytes());
            v.extend_from_slice(&2u32.to_le_bytes());
            v.extend_from_slice(&1u32.to_le_bytes());
            v.extend_from_slice(&2u32.to_le_bytes());
            v
        };
        let fs = vec![
            field(1, 0x83, &s),
            field(2, 0x80, &list),
            field(3, 0x86, &hash_link_map(&[(4, 5)])),
        ];
        let o = object(42, &fs);
        let parsed = object_fields(&o).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].bytes(&o), fs[0].as_slice());
        let (class, inner_f) = struct_fields(parsed[0].value(&o)).unwrap();
        assert_eq!(class, 99);
        assert_eq!(inner_f[1].value(parsed[0].value(&o)), b"\x02\x00hi");
        assert_eq!(
            object(
                42,
                &parsed
                    .iter()
                    .map(|f| f.bytes(&o).to_vec())
                    .collect::<Vec<_>>()
            ),
            o
        );
    }
}
