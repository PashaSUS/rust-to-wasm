//! Cryptography types and host-function wrappers (CDT‑compatible).
//!
//! The on-chain ABI representation of `public_key` / `signature` is a
//! discriminant byte (key kind) followed by the raw key/signature bytes.
//!
//! | Kind | Discriminant | Body length |
//! |------|--------------|-------------|
//! | `K1` (secp256k1) | `0` | 33 bytes (compressed pub) / 65 bytes (sig: recid + r + s) |
//! | `R1` (secp256r1) | `1` | 33 bytes / 65 bytes |
//! | `WA` (WebAuthn)  | `2` | variable (rest of buffer) |

use crate::checksum::{Checksum160, Checksum256, Checksum512};
use crate::serialize::{
    try_pack_varuint32, try_unpack_varuint32, DataStream, Error, Pack, Result, Unpack,
};

/// Maximum encoded length for a `public_key` on the wire (variant tag + body).
pub const MAX_PUBKEY_BYTES: usize = 128;
/// Maximum encoded length for a `signature` on the wire (variant tag + body).
pub const MAX_SIGNATURE_BYTES: usize = 256;

/// EOSIO public key — variant of `K1`, `R1`, or `WebAuthn` keys.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PublicKey {
    /// secp256k1 compressed public key (33 bytes).
    K1([u8; 33]),
    /// secp256r1 compressed public key (33 bytes).
    R1([u8; 33]),
    /// WebAuthn public key — opaque byte blob.
    WebAuthn { len: u8, body: [u8; 96] },
}

impl Default for PublicKey {
    fn default() -> Self {
        Self::K1([0u8; 33])
    }
}

impl PublicKey {
    pub const fn new_k1(bytes: [u8; 33]) -> Self {
        Self::K1(bytes)
    }

    pub const fn new_r1(bytes: [u8; 33]) -> Self {
        Self::R1(bytes)
    }

    /// Variant discriminant byte (0 = K1, 1 = R1, 2 = WA).
    pub const fn kind(&self) -> u8 {
        match self {
            Self::K1(_) => 0,
            Self::R1(_) => 1,
            Self::WebAuthn { .. } => 2,
        }
    }

    /// Raw on-chain serialized form (without the discriminant byte).
    pub fn body(&self) -> &[u8] {
        match self {
            Self::K1(b) | Self::R1(b) => b,
            Self::WebAuthn { len, body } => &body[..*len as usize],
        }
    }
}

impl Pack for PublicKey {
    fn pack_size(&self) -> usize {
        1 + self.body().len()
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_byte(self.kind())?;
        ds.try_write_bytes(self.body())
    }
}

impl Unpack for PublicKey {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        let tag = ds.try_read_byte()?;
        match tag {
            0 => Ok(Self::K1(ds.try_read_array::<33>()?)),
            1 => Ok(Self::R1(ds.try_read_array::<33>()?)),
            2 => {
                // WebAuthn: opaque payload — for safety we bound it to 96 bytes.
                // The remainder of the action data buffer is treated as the body.
                let remaining = ds.remaining();
                if remaining > 96 {
                    return Err(Error::BufferTooSmall {
                        requested: 96,
                        remaining,
                    });
                }
                let bytes = ds.try_read_bytes(remaining)?;
                let mut body = [0u8; 96];
                body[..remaining].copy_from_slice(bytes);
                Ok(Self::WebAuthn {
                    len: remaining as u8,
                    body,
                })
            }
            _ => Err(Error::InvalidBool(tag)),
        }
    }
}

/// EOSIO signature — variant of `K1`, `R1`, or `WebAuthn` signatures.
#[derive(Clone, Copy)]
pub enum Signature {
    K1([u8; 65]),
    R1([u8; 65]),
    WebAuthn { len: u16, body: [u8; 256] },
}

impl PartialEq for Signature {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::K1(a), Self::K1(b)) => a == b,
            (Self::R1(a), Self::R1(b)) => a == b,
            (
                Self::WebAuthn { len: la, body: ba },
                Self::WebAuthn { len: lb, body: bb },
            ) => la == lb && ba[..*la as usize] == bb[..*lb as usize],
            _ => false,
        }
    }
}

impl Eq for Signature {}

impl Default for Signature {
    fn default() -> Self {
        Self::K1([0u8; 65])
    }
}

impl Signature {
    pub const fn new_k1(bytes: [u8; 65]) -> Self {
        Self::K1(bytes)
    }

    pub const fn new_r1(bytes: [u8; 65]) -> Self {
        Self::R1(bytes)
    }

    pub const fn kind(&self) -> u8 {
        match self {
            Self::K1(_) => 0,
            Self::R1(_) => 1,
            Self::WebAuthn { .. } => 2,
        }
    }

    pub fn body(&self) -> &[u8] {
        match self {
            Self::K1(b) | Self::R1(b) => b,
            Self::WebAuthn { len, body } => &body[..*len as usize],
        }
    }
}

impl Pack for Signature {
    fn pack_size(&self) -> usize {
        1 + self.body().len()
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_byte(self.kind())?;
        ds.try_write_bytes(self.body())
    }
}

impl Unpack for Signature {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        let tag = ds.try_read_byte()?;
        match tag {
            0 => Ok(Self::K1(ds.try_read_array::<65>()?)),
            1 => Ok(Self::R1(ds.try_read_array::<65>()?)),
            2 => {
                let remaining = ds.remaining();
                if remaining > 256 {
                    return Err(Error::BufferTooSmall {
                        requested: 256,
                        remaining,
                    });
                }
                let bytes = ds.try_read_bytes(remaining)?;
                let mut body = [0u8; 256];
                body[..remaining].copy_from_slice(bytes);
                Ok(Self::WebAuthn {
                    len: remaining as u16,
                    body,
                })
            }
            _ => Err(Error::InvalidBool(tag)),
        }
    }
}

// Suppress an unused-import warning for `try_pack_varuint32`/`try_unpack_varuint32`
// that may appear if the file is built without consumers using them — the symbols
// are kept here so future `bytes` (Vec<u8>) impls can call them without a re-import.
#[allow(dead_code)]
fn _keep_varuint(ds: &mut DataStream) -> Result<u32> {
    let v = try_unpack_varuint32(ds)?;
    try_pack_varuint32(ds, v)?;
    Ok(v)
}

// ————————————————————————————————————————————————————————
// High-level wrappers around the EOSIO crypto host functions.
// ————————————————————————————————————————————————————————

/// Compute the SHA-256 hash of `data`.
pub fn sha256(data: &[u8]) -> Checksum256 {
    let mut hash = [0u8; 32];
    // SAFETY: `data.as_ptr()` is valid for `data.len()` bytes; `hash` is valid for 32 bytes.
    unsafe {
        crate::intrinsics::sha256(data.as_ptr(), data.len() as u32, hash.as_mut_ptr());
    }
    Checksum256(hash)
}

/// Compute the SHA-1 hash of `data`.
pub fn sha1(data: &[u8]) -> Checksum160 {
    let mut hash = [0u8; 20];
    unsafe {
        crate::intrinsics::sha1(data.as_ptr(), data.len() as u32, hash.as_mut_ptr());
    }
    Checksum160(hash)
}

/// Compute the SHA-512 hash of `data`.
pub fn sha512(data: &[u8]) -> Checksum512 {
    let mut hash = [0u8; 64];
    unsafe {
        crate::intrinsics::sha512(data.as_ptr(), data.len() as u32, hash.as_mut_ptr());
    }
    Checksum512(hash)
}

/// Compute the RIPEMD-160 hash of `data`.
pub fn ripemd160(data: &[u8]) -> Checksum160 {
    let mut hash = [0u8; 20];
    unsafe {
        crate::intrinsics::ripemd160(data.as_ptr(), data.len() as u32, hash.as_mut_ptr());
    }
    Checksum160(hash)
}

/// Abort if `sha256(data) != expected`.
pub fn assert_sha256(data: &[u8], expected: &Checksum256) {
    unsafe {
        crate::intrinsics::assert_sha256(data.as_ptr(), data.len() as u32, expected.0.as_ptr());
    }
}

/// Abort if `sha1(data) != expected`.
pub fn assert_sha1(data: &[u8], expected: &Checksum160) {
    unsafe {
        crate::intrinsics::assert_sha1(data.as_ptr(), data.len() as u32, expected.0.as_ptr());
    }
}

/// Abort if `sha512(data) != expected`.
pub fn assert_sha512(data: &[u8], expected: &Checksum512) {
    unsafe {
        crate::intrinsics::assert_sha512(data.as_ptr(), data.len() as u32, expected.0.as_ptr());
    }
}

/// Abort if `ripemd160(data) != expected`.
pub fn assert_ripemd160(data: &[u8], expected: &Checksum160) {
    unsafe {
        crate::intrinsics::assert_ripemd160(data.as_ptr(), data.len() as u32, expected.0.as_ptr());
    }
}

/// Recover the public key that signed `digest` with `sig`. Aborts on failure.
pub fn recover_key(digest: &Checksum256, sig: &Signature) -> PublicKey {
    let mut sig_buf = [0u8; MAX_SIGNATURE_BYTES];
    let sig_len = {
        let mut ds = DataStream::new(MAX_SIGNATURE_BYTES);
        sig.pack(&mut ds);
        let bytes = ds.as_slice();
        sig_buf[..bytes.len()].copy_from_slice(bytes);
        bytes.len()
    };
    let mut pub_buf = [0u8; MAX_PUBKEY_BYTES];
    // SAFETY: pointers are valid for the declared lengths; host function writes the
    // recovered key into `pub_buf` and returns the number of bytes written.
    let written = unsafe {
        crate::intrinsics::recover_key(
            digest.0.as_ptr(),
            sig_buf.as_ptr(),
            sig_len as u32,
            pub_buf.as_mut_ptr(),
            MAX_PUBKEY_BYTES as u32,
        )
    };
    crate::check(written > 0, "recover_key failed");
    let mut ds = DataStream::from_bytes(&pub_buf[..written as usize]);
    PublicKey::unpack(&mut ds)
}

/// Abort the transaction if `recover_key(digest, sig) != expected`.
pub fn assert_recover_key(digest: &Checksum256, sig: &Signature, expected: &PublicKey) {
    let mut sig_buf = [0u8; MAX_SIGNATURE_BYTES];
    let sig_len = {
        let mut ds = DataStream::new(MAX_SIGNATURE_BYTES);
        sig.pack(&mut ds);
        let bytes = ds.as_slice();
        sig_buf[..bytes.len()].copy_from_slice(bytes);
        bytes.len()
    };
    let mut pub_buf = [0u8; MAX_PUBKEY_BYTES];
    let pub_len = {
        let mut ds = DataStream::new(MAX_PUBKEY_BYTES);
        expected.pack(&mut ds);
        let bytes = ds.as_slice();
        pub_buf[..bytes.len()].copy_from_slice(bytes);
        bytes.len()
    };
    // SAFETY: pointers and lengths are valid for the duration of the call.
    unsafe {
        crate::intrinsics::assert_recover_key(
            digest.0.as_ptr(),
            sig_buf.as_ptr(),
            sig_len as u32,
            pub_buf.as_ptr(),
            pub_len as u32,
        );
    }
}
