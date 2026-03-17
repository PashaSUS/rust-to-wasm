/// EOSIO binary serialization (ABI-compatible packing/unpacking).
///
/// All EOSIO data is serialized as little-endian. Vectors are prefixed with a
/// varuint32 length. Strings are UTF-8 vectors.

/// A growable byte buffer used for packing/unpacking.
pub struct DataStream {
    buf: [u8; 1024],
    pos: usize,
    len: usize,
}

impl DataStream {
    pub fn new(_capacity: usize) -> Self {
        Self {
            buf: [0u8; 1024],
            pos: 0,
            len: 0,
        }
    }

    /// Create a DataStream from raw bytes for unpacking.
    pub fn from_bytes(data: &[u8]) -> Self {
        let mut buf = [0u8; 1024];
        let copy_len = if data.len() > 1024 { 1024 } else { data.len() };
        let mut i = 0;
        while i < copy_len {
            buf[i] = data[i];
            i += 1;
        }
        Self {
            buf,
            pos: 0,
            len: copy_len,
        }
    }

    pub fn write_byte(&mut self, b: u8) {
        if self.pos >= self.buf.len() {
            crate::check(false, "datastream write overflow");
            return;
        }
        self.buf[self.pos] = b;
        self.pos += 1;
        if self.pos > self.len {
            self.len = self.pos;
        }
    }

    pub fn read_byte(&mut self) -> u8 {
        if self.pos >= self.len {
            crate::check(false, "datastream read overrun");
            return 0;
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        b
    }

    pub fn write_bytes(&mut self, data: &[u8]) {
        for &b in data {
            self.write_byte(b);
        }
    }

    pub fn read_bytes(&mut self, len: usize) -> &[u8] {
        let start = self.pos;
        if start + len > self.len {
            crate::check(false, "datastream read_bytes overrun");
            let end = self.len;
            self.pos = end;
            return &self.buf[start..end];
        }
        self.pos = start + len;
        &self.buf[start..start + len]
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        if self.len > self.pos {
            self.len - self.pos
        } else {
            0
        }
    }

    pub fn reset(&mut self) {
        self.pos = 0;
    }
}

/// Trait for packing a value into an EOSIO binary stream.
pub trait Pack {
    fn pack(&self, ds: &mut DataStream);
    fn pack_size(&self) -> usize;
}

/// Trait for unpacking a value from an EOSIO binary stream.
pub trait Unpack: Sized {
    fn unpack(ds: &mut DataStream) -> Self;
}

// — Primitive type implementations —

impl Pack for bool {
    fn pack(&self, ds: &mut DataStream) {
        ds.write_byte(if *self { 1 } else { 0 });
    }
    fn pack_size(&self) -> usize { 1 }
}

impl Unpack for bool {
    fn unpack(ds: &mut DataStream) -> Self {
        ds.read_byte() != 0
    }
}

impl Pack for u8 {
    fn pack(&self, ds: &mut DataStream) {
        ds.write_byte(*self);
    }
    fn pack_size(&self) -> usize { 1 }
}

impl Unpack for u8 {
    fn unpack(ds: &mut DataStream) -> Self {
        ds.read_byte()
    }
}

impl Pack for i8 {
    fn pack(&self, ds: &mut DataStream) {
        ds.write_byte(*self as u8);
    }
    fn pack_size(&self) -> usize { 1 }
}

impl Unpack for i8 {
    fn unpack(ds: &mut DataStream) -> Self {
        ds.read_byte() as i8
    }
}

macro_rules! impl_pack_int {
    ($ty:ty, $size:expr) => {
        impl Pack for $ty {
            fn pack(&self, ds: &mut DataStream) {
                let bytes = self.to_le_bytes();
                ds.write_bytes(&bytes);
            }
            fn pack_size(&self) -> usize { $size }
        }
        impl Unpack for $ty {
            fn unpack(ds: &mut DataStream) -> Self {
                let mut bytes = [0u8; $size];
                let mut i = 0;
                while i < $size {
                    bytes[i] = ds.read_byte();
                    i += 1;
                }
                <$ty>::from_le_bytes(bytes)
            }
        }
    };
}

impl_pack_int!(u16, 2);
impl_pack_int!(i16, 2);
impl_pack_int!(u32, 4);
impl_pack_int!(i32, 4);
impl_pack_int!(u64, 8);
impl_pack_int!(i64, 8);
impl_pack_int!(u128, 16);
impl_pack_int!(i128, 16);
impl_pack_int!(f32, 4);
impl_pack_int!(f64, 8);

/// Pack a varuint32 (used for vector lengths in EOSIO ABI).
#[allow(dead_code)]
pub fn pack_varuint32(ds: &mut DataStream, mut val: u32) {
    loop {
        let mut byte = (val & 0x7f) as u8;
        val >>= 7;
        if val > 0 {
            byte |= 0x80;
        }
        ds.write_byte(byte);
        if val == 0 {
            break;
        }
    }
}

#[allow(dead_code)]
pub fn unpack_varuint32(ds: &mut DataStream) -> u32 {
    let mut val: u32 = 0;
    let mut shift = 0;
    loop {
        let byte = ds.read_byte();
        val |= ((byte & 0x7f) as u32) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    val
}
