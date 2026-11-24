//! Fast fingerprint of anything serde can save, used by undo to notice changes.
//! It walks the same fields the saved project has, but hashes numbers as raw bits instead of
//! writing them out as text, so large AFM images and spectra maps cost milliseconds, not
//! a whole save. `bytes` is the in-memory size of the data walked (8 per number).

use serde::ser::{self, Serialize};

pub struct Hash {
    state: u64,
    pub bytes: usize,
}

const K: u64 = 0x9E37_79B9_7F4A_7C15;

impl Hash {
    fn word(&mut self, w: u64) {
        self.state = (self.state ^ w).wrapping_mul(K);
        self.state ^= self.state >> 29;
    }
    fn raw(&mut self, b: &[u8]) {
        self.word(b.len() as u64);
        let mut chunks = b.chunks_exact(8);
        for c in &mut chunks {
            self.word(u64::from_le_bytes(c.try_into().unwrap()));
        }
        let mut last = [0u8; 8];
        let rest = chunks.remainder();
        last[..rest.len()].copy_from_slice(rest);
        self.word(u64::from_le_bytes(last));
        self.bytes += b.len();
    }
    fn tag(&mut self, t: u64, bytes: usize) {
        self.word(t);
        self.bytes += bytes;
    }
}

/// Fingerprint and approximate size in bytes.
pub fn fingerprint<T: Serialize>(v: &T) -> (u64, usize) {
    let mut h = Hash { state: 0x243F_6A88_85A3_08D3, bytes: 0 };
    let _ = v.serialize(&mut h);
    (h.state, h.bytes)
}

#[derive(Debug)]
pub struct Never;
impl std::fmt::Display for Never {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("hash")
    }
}
impl std::error::Error for Never {}
impl ser::Error for Never {
    fn custom<M: std::fmt::Display>(_: M) -> Self {
        Never
    }
}

type R = Result<(), Never>;

impl ser::Serializer for &mut Hash {
    type Ok = ();
    type Error = Never;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_bool(self, v: bool) -> R {
        self.tag(1 + v as u64, 1);
        Ok(())
    }
    fn serialize_i8(self, v: i8) -> R {
        self.serialize_i64(v as i64)
    }
    fn serialize_i16(self, v: i16) -> R {
        self.serialize_i64(v as i64)
    }
    fn serialize_i32(self, v: i32) -> R {
        self.serialize_i64(v as i64)
    }
    fn serialize_i64(self, v: i64) -> R {
        self.tag(v as u64, 8);
        Ok(())
    }
    fn serialize_u8(self, v: u8) -> R {
        self.tag(v as u64, 1);
        Ok(())
    }
    fn serialize_u16(self, v: u16) -> R {
        self.serialize_u64(v as u64)
    }
    fn serialize_u32(self, v: u32) -> R {
        self.serialize_u64(v as u64)
    }
    fn serialize_u64(self, v: u64) -> R {
        self.tag(v, 8);
        Ok(())
    }
    fn serialize_f32(self, v: f32) -> R {
        self.tag(v.to_bits() as u64, 4);
        Ok(())
    }
    fn serialize_f64(self, v: f64) -> R {
        self.tag(v.to_bits(), 8);
        Ok(())
    }
    fn serialize_char(self, v: char) -> R {
        self.tag(v as u64, 4);
        Ok(())
    }
    fn serialize_str(self, v: &str) -> R {
        self.raw(v.as_bytes());
        Ok(())
    }
    fn serialize_bytes(self, v: &[u8]) -> R {
        self.raw(v);
        Ok(())
    }
    fn serialize_none(self) -> R {
        self.tag(0xA0, 1);
        Ok(())
    }
    fn serialize_some<T: ?Sized + Serialize>(self, v: &T) -> R {
        self.tag(0xA1, 1);
        v.serialize(self)
    }
    fn serialize_unit(self) -> R {
        self.tag(0xA2, 0);
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> R {
        self.serialize_unit()
    }
    fn serialize_unit_variant(self, _: &'static str, i: u32, _: &'static str) -> R {
        self.tag(0xB000 + i as u64, 4);
        Ok(())
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, _: &'static str, v: &T) -> R {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(self, _: &'static str, i: u32, _: &'static str, v: &T) -> R {
        self.tag(0xB000 + i as u64, 4);
        v.serialize(self)
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self, Never> {
        self.tag(0xC000_0000 ^ len.unwrap_or(usize::MAX) as u64, 8);
        Ok(self)
    }
    fn serialize_tuple(self, len: usize) -> Result<Self, Never> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _: &'static str, len: usize) -> Result<Self, Never> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_variant(self, _: &'static str, i: u32, _: &'static str, len: usize) -> Result<Self, Never> {
        self.tag(0xB000 + i as u64, 4);
        self.serialize_seq(Some(len))
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Self, Never> {
        self.tag(0xD000_0000 ^ len.unwrap_or(usize::MAX) as u64, 8);
        Ok(self)
    }
    fn serialize_struct(self, _: &'static str, len: usize) -> Result<Self, Never> {
        self.tag(0xE000_0000 ^ len as u64, 0);
        Ok(self)
    }
    fn serialize_struct_variant(self, _: &'static str, i: u32, _: &'static str, len: usize) -> Result<Self, Never> {
        self.tag(0xB000 + i as u64, 4);
        self.serialize_struct("", len)
    }
}

macro_rules! compound {
    ($tr:ident, $f:ident $(, $key:ident)?) => {
        impl ser::$tr for &mut Hash {
            type Ok = ();
            type Error = Never;
            fn $f<T: ?Sized + Serialize>(&mut self, $($key: &'static str,)? v: &T) -> R {
                $( self.raw($key.as_bytes()); )?
                v.serialize(&mut **self)
            }
            fn end(self) -> R {
                self.tag(0xF0, 0);
                Ok(())
            }
        }
    };
}
compound!(SerializeSeq, serialize_element);
compound!(SerializeTuple, serialize_element);
compound!(SerializeTupleStruct, serialize_field);
compound!(SerializeTupleVariant, serialize_field);
compound!(SerializeStruct, serialize_field, key);
compound!(SerializeStructVariant, serialize_field, key);

impl ser::SerializeMap for &mut Hash {
    type Ok = ();
    type Error = Never;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, k: &T) -> R {
        k.serialize(&mut **self)
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, v: &T) -> R {
        v.serialize(&mut **self)
    }
    fn end(self) -> R {
        self.tag(0xF1, 0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::fingerprint;

    #[test]
    fn changes_are_noticed_and_fast() {
        let mut v: Vec<f64> = (0..4_000_000).map(|i| i as f64 * 0.5).collect();
        let t = std::time::Instant::now();
        let (a, bytes) = fingerprint(&v);
        let took = t.elapsed();
        let t2 = std::time::Instant::now();
        let json = serde_json::to_vec(&v).unwrap().len();
        println!("4M numbers: fingerprint {took:?}, saving as text {:?} ({json} bytes)", t2.elapsed());
        assert_eq!(fingerprint(&v).0, a);
        assert!(bytes >= 32_000_000);
        v[123_456] += 1e-9; // smallest step that changes 61728.0
        assert_ne!(fingerprint(&v).0, a);
        assert_ne!(fingerprint(&("ab", "c")).0, fingerprint(&("a", "bc")).0);
        assert_ne!(fingerprint(&Some(0u8)).0, fingerprint(&None::<u8>).0);
        assert!(took.as_millis() < 500, "fingerprint of 4M numbers took {took:?}");
    }
}
