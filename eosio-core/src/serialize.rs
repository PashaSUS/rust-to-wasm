/// EOSIO binary serialization (ABI-compatible packing/unpacking).
///
/// All EOSIO data is serialized as little-endian. Vectors are prefixed with a
/// varuint32 length. Strings are UTF-8 vectors.

pub const DATASTREAM_STACK_CAPACITY: usize = 1024;

/// Errors returned by the fallible serialization API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BufferTooSmall { requested: usize, remaining: usize },
    CapacityExceeded { requested: usize, capacity: usize },
    InvalidBool(u8),
    InvalidUtf8,
    VarUint32TooLong,
    TrailingBytes { remaining: usize },
}

pub type Result<T> = core::result::Result<T, Error>;

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BufferTooSmall { requested, remaining } => {
                f.write_str("read overrun: need ")?;
                // no format! in no_std, use Debug for numbers
                write!(f, "{}", requested)?;
                f.write_str(" bytes, ")?;
                write!(f, "{}", remaining)?;
                f.write_str(" remaining")
            }
            Self::CapacityExceeded { requested, capacity } => {
                f.write_str("write overflow: need ")?;
                write!(f, "{}", requested)?;
                f.write_str(" bytes, capacity ")?;
                write!(f, "{}", capacity)
            }
            Self::InvalidBool(v) => {
                f.write_str("invalid bool: ")?;
                write!(f, "{}", v)
            }
            Self::InvalidUtf8 => f.write_str("invalid utf-8"),
            Self::VarUint32TooLong => f.write_str("varuint32 too large"),
            Self::TrailingBytes { remaining } => {
                f.write_str("trailing bytes: ")?;
                write!(f, "{}", remaining)
            }
        }
    }
}

impl Error {
    pub const fn message(&self) -> &'static str {
        match self {
            Self::BufferTooSmall { .. } => "datastream read overrun",
            Self::CapacityExceeded { .. } => "datastream write overflow",
            Self::InvalidBool(_) => "invalid bool encoding",
            Self::InvalidUtf8 => "invalid utf-8 string",
            Self::VarUint32TooLong => "varuint32 too large",
            Self::TrailingBytes { .. } => "trailing bytes after decode",
        }
    }

    pub fn abort(self) -> ! {
        crate::check(false, self.message());
        #[cfg(test)]
        panic!("serialization error: {}", self.message());
        #[cfg(not(test))]
        unsafe {
            core::hint::unreachable_unchecked()
        }
    }
}

/// A stack-backed byte buffer used for packing/unpacking.
///
/// The requested capacity is honored up to `DATASTREAM_STACK_CAPACITY`. Writes
/// beyond that capacity return an error through the fallible API.
pub struct DataStream {
    buf: [u8; DATASTREAM_STACK_CAPACITY],
    pos: usize,
    len: usize,
    capacity: usize,
}

impl DataStream {
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: [0u8; DATASTREAM_STACK_CAPACITY],
            pos: 0,
            len: 0,
            capacity: core::cmp::min(capacity, DATASTREAM_STACK_CAPACITY),
        }
    }

    /// Create a `DataStream` from raw bytes for unpacking.
    pub fn try_from_bytes(data: &[u8]) -> Result<Self> {
        let mut ds = Self::new(data.len());
        ds.try_write_bytes(data)?;
        ds.reset();
        Ok(ds)
    }

    /// Create a `DataStream` from raw bytes for unpacking.
    pub fn from_bytes(data: &[u8]) -> Self {
        match Self::try_from_bytes(data) {
            Ok(ds) => ds,
            Err(err) => err.abort(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.len.saturating_sub(self.pos)
    }

    pub fn remaining_capacity(&self) -> usize {
        self.capacity.saturating_sub(self.len)
    }

    pub fn is_finished(&self) -> bool {
        self.remaining() == 0
    }

    pub fn ensure_finished(&self) -> Result<()> {
        if self.is_finished() {
            Ok(())
        } else {
            Err(Error::TrailingBytes {
                remaining: self.remaining(),
            })
        }
    }

    pub fn try_advance(&mut self, n: usize) -> Result<()> {
        if n > self.remaining() {
            return Err(Error::BufferTooSmall {
                requested: n,
                remaining: self.remaining(),
            });
        }
        self.pos += n;
        Ok(())
    }

    pub fn advance(&mut self, n: usize) {
        if let Err(err) = self.try_advance(n) {
            err.abort();
        }
    }

    pub fn try_write_byte(&mut self, b: u8) -> Result<()> {
        if self.len >= self.capacity {
            return Err(Error::CapacityExceeded {
                requested: self.len + 1,
                capacity: self.capacity,
            });
        }
        self.buf[self.len] = b;
        self.len += 1;
        self.pos = self.len;
        Ok(())
    }

    pub fn write_byte(&mut self, b: u8) {
        if let Err(err) = self.try_write_byte(b) {
            err.abort();
        }
    }

    pub fn try_write_bytes(&mut self, data: &[u8]) -> Result<()> {
        if data.len() > self.remaining_capacity() {
            return Err(Error::CapacityExceeded {
                requested: self.len + data.len(),
                capacity: self.capacity,
            });
        }

        let start = self.len;
        let end = start + data.len();
        self.buf[start..end].copy_from_slice(data);
        self.len = end;
        self.pos = self.len;
        Ok(())
    }

    pub fn write_bytes(&mut self, data: &[u8]) {
        if let Err(err) = self.try_write_bytes(data) {
            err.abort();
        }
    }

    pub fn try_read_byte(&mut self) -> Result<u8> {
        if self.pos >= self.len {
            return Err(Error::BufferTooSmall {
                requested: 1,
                remaining: 0,
            });
        }

        let byte = self.buf[self.pos];
        self.pos += 1;
        Ok(byte)
    }

    pub fn read_byte(&mut self) -> u8 {
        match self.try_read_byte() {
            Ok(byte) => byte,
            Err(err) => err.abort(),
        }
    }

    pub fn try_read_bytes(&mut self, len: usize) -> Result<&[u8]> {
        if len > self.remaining() {
            return Err(Error::BufferTooSmall {
                requested: len,
                remaining: self.remaining(),
            });
        }

        let start = self.pos;
        let end = start + len;
        self.pos = end;
        Ok(&self.buf[start..end])
    }

    pub fn read_bytes(&mut self, len: usize) -> &[u8] {
        match self.try_read_bytes(len) {
            Ok(bytes) => bytes,
            Err(err) => err.abort(),
        }
    }

    pub fn try_read_array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let bytes = self.try_read_bytes(N)?;
        let mut array = [0u8; N];
        array.copy_from_slice(bytes);
        Ok(array)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    pub fn reset(&mut self) {
        self.pos = 0;
    }

    pub fn clear(&mut self) {
        self.pos = 0;
        self.len = 0;
    }
}

/// Trait for packing a value into an EOSIO binary stream.
pub trait Pack {
    fn pack_size(&self) -> usize;

    fn try_pack(&self, ds: &mut DataStream) -> Result<()>;

    fn pack(&self, ds: &mut DataStream) {
        if let Err(err) = self.try_pack(ds) {
            err.abort();
        }
    }
}

/// Trait for unpacking a value from an EOSIO binary stream.
pub trait Unpack: Sized {
    fn try_unpack(ds: &mut DataStream) -> Result<Self>;

    fn unpack(ds: &mut DataStream) -> Self {
        match Self::try_unpack(ds) {
            Ok(value) => value,
            Err(err) => err.abort(),
        }
    }
}

// Primitive type implementations.

impl Pack for bool {
    fn pack_size(&self) -> usize { 1 }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_byte(if *self { 1 } else { 0 })
    }
}

impl Unpack for bool {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        match ds.try_read_byte()? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(Error::InvalidBool(value)),
        }
    }
}

impl Pack for u8 {
    fn pack_size(&self) -> usize { 1 }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_byte(*self)
    }
}

impl Unpack for u8 {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        ds.try_read_byte()
    }
}

impl Pack for i8 {
    fn pack_size(&self) -> usize { 1 }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_byte(*self as u8)
    }
}

impl Unpack for i8 {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(ds.try_read_byte()? as i8)
    }
}

macro_rules! impl_pack_int {
    ($ty:ty, $size:expr) => {
        impl Pack for $ty {
            fn pack_size(&self) -> usize { $size }

            fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
                ds.try_write_bytes(&self.to_le_bytes())
            }
        }

        impl Unpack for $ty {
            fn try_unpack(ds: &mut DataStream) -> Result<Self> {
                Ok(<$ty>::from_le_bytes(ds.try_read_array::<$size>()?))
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

pub const fn packed_varuint32_size(mut value: u32) -> usize {
    let mut size = 1usize;
    while value >= 0x80 {
        value >>= 7;
        size += 1;
    }
    size
}

/// Pack a varuint32 (used for vector lengths in EOSIO ABI).
pub fn try_pack_varuint32(ds: &mut DataStream, mut value: u32) -> Result<()> {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value > 0 {
            byte |= 0x80;
        }
        ds.try_write_byte(byte)?;
        if value == 0 {
            break;
        }
    }
    Ok(())
}

pub fn try_unpack_varuint32(ds: &mut DataStream) -> Result<u32> {
    let mut value = 0u32;
    let mut shift = 0u32;

    loop {
        let byte = ds.try_read_byte()?;
        let bits = (byte & 0x7f) as u32;

        if shift == 28 {
            // 5th (final) byte: only 4 bits fit into a u32.
            if bits > 0x0f {
                return Err(Error::VarUint32TooLong);
            }
            value |= bits << shift;
            if byte & 0x80 != 0 {
                return Err(Error::VarUint32TooLong);
            }
            return Ok(value);
        }

        value |= bits << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
        shift += 7;
    }
}

/// Implement `Pack`/`Unpack` for a `#[repr(transparent)]` newtype wrapping `u64`.
///
/// The type must have a `pub` field `.0` of type `u64` and a constructor that
/// takes a single `u64` (i.e. tuple-struct `Foo(pub u64)`).
macro_rules! impl_pack_u64_newtype {
    ($ty:ty) => {
        impl $crate::serialize::Pack for $ty {
            fn pack_size(&self) -> usize { 8 }

            fn try_pack(&self, ds: &mut $crate::serialize::DataStream) -> $crate::serialize::Result<()> {
                <u64 as $crate::serialize::Pack>::try_pack(&self.0, ds)
            }
        }

        impl $crate::serialize::Unpack for $ty {
            fn try_unpack(ds: &mut $crate::serialize::DataStream) -> $crate::serialize::Result<Self> {
                Ok(Self(<u64 as $crate::serialize::Unpack>::try_unpack(ds)?))
            }
        }
    };
}

pub(crate) use impl_pack_u64_newtype;

// --- Vec<T> Pack/Unpack ---

impl<T: Pack> Pack for alloc::vec::Vec<T> {
    fn pack_size(&self) -> usize {
        let len = self.len() as u32;
        let mut size = packed_varuint32_size(len);
        for item in self.iter() {
            size += item.pack_size();
        }
        size
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        try_pack_varuint32(ds, self.len() as u32)?;
        for item in self.iter() {
            item.try_pack(ds)?;
        }
        Ok(())
    }
}

impl<T: Unpack> Unpack for alloc::vec::Vec<T> {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        let len = try_unpack_varuint32(ds)? as usize;
        let mut vec = alloc::vec::Vec::with_capacity(len);
        for _ in 0..len {
            vec.push(T::try_unpack(ds)?);
        }
        Ok(vec)
    }
}

// --- Tuple Pack impls (arity 2–8) ---

macro_rules! impl_pack_tuple {
    ( $( $T:ident : $idx:tt ),+ ) => {
        impl< $( $T: Pack ),+ > Pack for ( $( $T, )+ ) {
            fn pack_size(&self) -> usize {
                0 $( + self.$idx.pack_size() )+
            }

            fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
                $( self.$idx.try_pack(ds)?; )+
                Ok(())
            }
        }

        impl< $( $T: Unpack ),+ > Unpack for ( $( $T, )+ ) {
            fn try_unpack(ds: &mut DataStream) -> Result<Self> {
                Ok(( $( $T::try_unpack(ds)?, )+ ))
            }
        }
    };
}

impl_pack_tuple!(A: 0, B: 1);
impl_pack_tuple!(A: 0, B: 1, C: 2);
impl_pack_tuple!(A: 0, B: 1, C: 2, D: 3);
impl_pack_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4);
impl_pack_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5);
impl_pack_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6);
impl_pack_tuple!(A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7);

// --- Option<T> Pack/Unpack ---
//
// EOSIO encodes `optional<T>` as a single discriminant byte (0 = absent,
// 1 = present) followed by the inner value if present.

impl<T: Pack> Pack for Option<T> {
    fn pack_size(&self) -> usize {
        match self {
            Some(v) => 1 + v.pack_size(),
            None => 1,
        }
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        match self {
            Some(v) => {
                ds.try_write_byte(1)?;
                v.try_pack(ds)
            }
            None => ds.try_write_byte(0),
        }
    }
}

impl<T: Unpack> Unpack for Option<T> {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        match ds.try_read_byte()? {
            0 => Ok(None),
            1 => Ok(Some(T::try_unpack(ds)?)),
            tag => Err(Error::InvalidBool(tag)),
        }
    }
}

// --- BinaryExtension<T> ---
//
// Used by the EOSIO `binary_extension` ABI type for forward-compatible action
// arguments. On the wire it's the inner value if present, or *nothing* (zero
// bytes) if absent. Older binaries silently consume the missing tail.

/// `binary_extension<T>` — forward‑compatible optional trailing field.
#[derive(Clone, Default)]
pub struct BinaryExtension<T>(pub Option<T>);

impl<T> BinaryExtension<T> {
    pub const fn none() -> Self {
        Self(None)
    }

    pub const fn some(value: T) -> Self {
        Self(Some(value))
    }

    pub fn has_value(&self) -> bool {
        self.0.is_some()
    }

    pub fn value(&self) -> Option<&T> {
        self.0.as_ref()
    }

    pub fn into_inner(self) -> Option<T> {
        self.0
    }
}

impl<T: Pack> Pack for BinaryExtension<T> {
    fn pack_size(&self) -> usize {
        match &self.0 {
            Some(v) => v.pack_size(),
            None => 0,
        }
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        if let Some(v) = &self.0 {
            v.try_pack(ds)?;
        }
        Ok(())
    }
}

impl<T: Unpack> Unpack for BinaryExtension<T> {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        if ds.remaining() == 0 {
            Ok(Self(None))
        } else {
            Ok(Self(Some(T::try_unpack(ds)?)))
        }
    }
}

// --- [T; N] (fixed-size arrays) ---
//
// EOSIO ABIs treat `T[N]` as N elements packed contiguously *without* a length
// prefix (in contrast to `T[]` which is varuint32-length-prefixed via `Vec<T>`).

impl<T: Pack + Default + Copy, const N: usize> Pack for [T; N] {
    fn pack_size(&self) -> usize {
        let mut size = 0;
        let mut i = 0;
        while i < N {
            size += self[i].pack_size();
            i += 1;
        }
        size
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        for item in self.iter() {
            item.try_pack(ds)?;
        }
        Ok(())
    }
}

impl<T: Unpack + Default + Copy, const N: usize> Unpack for [T; N] {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        let mut out: [T; N] = [T::default(); N];
        for slot in out.iter_mut() {
            *slot = T::try_unpack(ds)?;
        }
        Ok(out)
    }
}
