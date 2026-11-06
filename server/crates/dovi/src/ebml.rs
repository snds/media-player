//! EBML, Matroska's byte layout: every element is an ID, a length, then its contents. Both the ID and
//! the length are variable-width numbers whose first byte says how wide they are.

use crate::error::ConvertError;

/// An element's ID, its length (`None` if it says "unknown") and how many bytes those two took.
#[derive(Clone, Copy, Debug)]
pub struct Head {
    pub id: u32,
    pub size: Option<u64>,
    pub len: usize,
}

/// Reads an element's head. `None` means not enough bytes yet.
pub fn read_head(data: &[u8]) -> Result<Option<Head>, ConvertError> {
    let Some((id, id_len)) = read_id(data)? else {
        return Ok(None);
    };
    let Some((size, size_len)) = read_size(&data[id_len..])? else {
        return Ok(None);
    };
    Ok(Some(Head {
        id,
        size,
        len: id_len + size_len,
    }))
}

fn read_id(data: &[u8]) -> Result<Option<(u32, usize)>, ConvertError> {
    let Some(&first) = data.first() else {
        return Ok(None);
    };
    let width = first.leading_zeros() as usize + 1;
    if width > 4 {
        return Err(ConvertError::Malformed("an element ID is too long"));
    }
    if data.len() < width {
        return Ok(None);
    }
    let id = data[..width]
        .iter()
        .fold(0u32, |n, b| (n << 8) | u32::from(*b));
    Ok(Some((id, width)))
}

/// Reads a length. `Some((None, _))` is the all-ones pattern, which means "unknown".
pub fn read_size(data: &[u8]) -> Result<Option<(Option<u64>, usize)>, ConvertError> {
    let Some(&first) = data.first() else {
        return Ok(None);
    };
    let width = first.leading_zeros() as usize + 1;
    if width > 8 {
        return Err(ConvertError::Malformed("an element length is too long"));
    }
    if data.len() < width {
        return Ok(None);
    }
    let marker = 1u64 << (7 * width);
    let raw = data[..width]
        .iter()
        .fold(0u64, |n, b| (n << 8) | u64::from(*b));
    let value = raw & (marker - 1);
    let unknown = value == marker - 1;
    Ok(Some((if unknown { None } else { Some(value) }, width)))
}

pub fn write_id(out: &mut Vec<u8>, id: u32) {
    let bytes = id.to_be_bytes();
    let skip = bytes.iter().take_while(|b| **b == 0).count();
    out.extend_from_slice(&bytes[skip..]);
}

/// Writes a length in as few bytes as it fits.
pub fn write_size(out: &mut Vec<u8>, size: u64) {
    // Width w holds values up to 2^(7w) - 2, because all ones means "unknown".
    let width = (1..=8usize)
        .find(|w| size < (1u64 << (7 * w)) - 1)
        .unwrap_or(8);
    let marked = size | (1u64 << (7 * width));
    out.extend_from_slice(&marked.to_be_bytes()[8 - width..]);
}

pub const UNKNOWN_SIZE: [u8; 8] = [0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];

pub fn write_element(out: &mut Vec<u8>, id: u32, payload: &[u8]) {
    write_id(out, id);
    write_size(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

pub fn write_uint_element(out: &mut Vec<u8>, id: u32, value: u64) {
    let bytes = value.to_be_bytes();
    let skip = bytes.iter().take_while(|b| **b == 0).count().min(7);
    write_element(out, id, &bytes[skip..]);
}

/// Reads a big-endian unsigned number element's contents.
pub fn read_uint(payload: &[u8]) -> Result<u64, ConvertError> {
    if payload.len() > 8 {
        return Err(ConvertError::Malformed("a number element is too long"));
    }
    Ok(payload.iter().fold(0u64, |n, b| (n << 8) | u64::from(*b)))
}

/// One element inside a master element.
#[derive(Clone, Copy, Debug)]
pub struct Child<'a> {
    pub id: u32,
    /// Head and contents, exactly as they arrived.
    pub raw: &'a [u8],
    pub payload: &'a [u8],
}

/// Walks the elements inside a master element whose whole contents are in memory.
pub struct Children<'a> {
    data: &'a [u8],
}

pub fn children(data: &[u8]) -> Children<'_> {
    Children { data }
}

impl<'a> Iterator for Children<'a> {
    type Item = Result<Child<'a>, ConvertError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.data.is_empty() {
            return None;
        }
        let step = (|| {
            let head = read_head(self.data)?.ok_or(ConvertError::Truncated)?;
            let size = head.size.ok_or(ConvertError::UnknownSize("a child"))?;
            let end = usize::try_from(size)
                .ok()
                .and_then(|s| s.checked_add(head.len))
                .filter(|e| *e <= self.data.len())
                .ok_or(ConvertError::Truncated)?;
            let child = Child {
                id: head.id,
                raw: &self.data[..end],
                payload: &self.data[head.len..end],
            };
            self.data = &self.data[end..];
            Ok(child)
        })();
        if step.is_err() {
            self.data = &[];
        }
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_round_trip_at_every_width() {
        for size in [0, 1, 126, 127, 16382, 16383, 2_097_150, 2_097_151, 1 << 35] {
            let mut out = vec![];
            write_size(&mut out, size);
            let (read, len) = read_size(&out).unwrap().unwrap();
            assert_eq!((read, len), (Some(size), out.len()), "{size}");
        }
    }

    #[test]
    fn all_ones_is_unknown_at_any_width() {
        assert_eq!(read_size(&[0xff]).unwrap().unwrap(), (None, 1));
        assert_eq!(read_size(&UNKNOWN_SIZE).unwrap().unwrap(), (None, 8));
    }

    #[test]
    fn not_enough_bytes_means_wait_and_nonsense_means_stop() {
        assert!(read_head(&[0x1a, 0x45]).unwrap().is_none());
        assert!(read_head(&[0xa3, 0x40]).unwrap().is_none());
        assert!(read_head(&[0x00, 0x00]).is_err());
    }

    #[test]
    fn a_child_longer_than_its_parent_is_an_error() {
        let bad = [0xa3, 0x85, 1, 2];
        let got: Vec<_> = children(&bad).collect();
        assert_eq!(got.len(), 1);
        assert!(got[0].is_err());
    }
}
