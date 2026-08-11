//! Cryptography types and host-function wrappers (CDT‑compatible).
//!
//! The on-chain ABI representation of `public_key` / `signature` is a
//! discriminant byte (key kind) followed by the raw key/signature bytes.
//!
//! | Kind | Discriminant | Body length |
//! |------|--------------|-------------|
//! | `K1` (secp256k1) | `0` | 33 bytes (compressed pub) / 65 bytes (sig: recid + r + s) |
//! | `R1` (secp256r1) | `1` | 33 bytes / 65 bytes |
//! | `WA` (WebAuthn) public key | `2` | 33-byte key + presence byte + `string` RP ID |
//! | `WA` (WebAuthn) signature | `2` | 65-byte signature + `bytes` auth data + `string` client JSON |

use crate::checksum::{Checksum160, Checksum256, Checksum512};
use crate::serialize::{Bytes, DataStream, Error, Pack, Result, Unpack};
use crate::EosioString;

/// Output capacity used for the key returned by the host `recover_key` intrinsic.
/// Recovered keys are currently the fixed-size K1/R1 variants; WebAuthn values
/// elsewhere in an ABI remain dynamically sized.
const RECOVERED_PUBKEY_BUFFER_CAPACITY: usize = 128;
/// EOSIO public key — variant of `K1`, `R1`, or `WebAuthn` keys.
#[derive(Clone, PartialEq, Eq)]
pub enum PublicKey {
    /// secp256k1 compressed public key (33 bytes).
    K1([u8; 33]),
    /// secp256r1 compressed public key (33 bytes).
    R1([u8; 33]),
    /// WebAuthn public key in CDT field order.
    WebAuthn {
        key: [u8; 33],
        user_presence: u8,
        rpid: EosioString,
    },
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
}

impl Pack for PublicKey {
    fn pack_size(&self) -> usize {
        match self {
            Self::K1(_) | Self::R1(_) => 34,
            Self::WebAuthn { rpid, .. } => 35 + rpid.pack_size(),
        }
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_byte(self.kind())?;
        match self {
            Self::K1(bytes) | Self::R1(bytes) => ds.try_write_bytes(bytes),
            Self::WebAuthn {
                key,
                user_presence,
                rpid,
            } => {
                ds.try_write_bytes(key)?;
                user_presence.try_pack(ds)?;
                rpid.try_pack(ds)
            }
        }
    }
}

impl Unpack for PublicKey {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        let tag = ds.try_read_byte()?;
        match tag {
            0 => Ok(Self::K1(ds.try_read_array::<33>()?)),
            1 => Ok(Self::R1(ds.try_read_array::<33>()?)),
            2 => Ok(Self::WebAuthn {
                key: ds.try_read_array::<33>()?,
                user_presence: u8::try_unpack(ds)?,
                rpid: EosioString::try_unpack(ds)?,
            }),
            _ => Err(Error::InvalidVariant(tag)),
        }
    }
}

/// EOSIO signature — variant of `K1`, `R1`, or `WebAuthn` signatures.
#[derive(Clone, PartialEq, Eq)]
pub enum Signature {
    K1([u8; 65]),
    R1([u8; 65]),
    WebAuthn {
        compact_signature: [u8; 65],
        auth_data: Bytes,
        client_json: EosioString,
    },
}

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
}

impl Pack for Signature {
    fn pack_size(&self) -> usize {
        match self {
            Self::K1(_) | Self::R1(_) => 66,
            Self::WebAuthn {
                auth_data,
                client_json,
                ..
            } => 66 + auth_data.pack_size() + client_json.pack_size(),
        }
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_byte(self.kind())?;
        match self {
            Self::K1(bytes) | Self::R1(bytes) => ds.try_write_bytes(bytes),
            Self::WebAuthn {
                compact_signature,
                auth_data,
                client_json,
            } => {
                ds.try_write_bytes(compact_signature)?;
                auth_data.try_pack(ds)?;
                client_json.try_pack(ds)
            }
        }
    }
}

impl Unpack for Signature {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        let tag = ds.try_read_byte()?;
        match tag {
            0 => Ok(Self::K1(ds.try_read_array::<65>()?)),
            1 => Ok(Self::R1(ds.try_read_array::<65>()?)),
            2 => Ok(Self::WebAuthn {
                compact_signature: ds.try_read_array::<65>()?,
                auth_data: Bytes::try_unpack(ds)?,
                client_json: EosioString::try_unpack(ds)?,
            }),
            _ => Err(Error::InvalidVariant(tag)),
        }
    }
}

// Suppress an unused-import warning for `try_pack_varuint32`/`try_unpack_varuint32`
// that may appear if the file is built without consumers using them — the symbols
// are kept here so future `bytes` (Vec<u8>) impls can call them without a re-import.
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
    let mut sig_ds = DataStream::new(sig.pack_size());
    sig.pack(&mut sig_ds);
    let sig_buf = sig_ds.as_slice();
    let mut pub_buf = [0u8; RECOVERED_PUBKEY_BUFFER_CAPACITY];
    // SAFETY: pointers are valid for the declared lengths; host function writes the
    // recovered key into `pub_buf` and returns the number of bytes written.
    let written = unsafe {
        crate::intrinsics::recover_key(
            digest.0.as_ptr(),
            sig_buf.as_ptr(),
            sig_buf.len() as u32,
            pub_buf.as_mut_ptr(),
            RECOVERED_PUBKEY_BUFFER_CAPACITY as u32,
        )
    };
    crate::check(written > 0, "recover_key failed");
    let mut ds = DataStream::from_bytes(&pub_buf[..written as usize]);
    PublicKey::unpack(&mut ds)
}

/// Abort the transaction if `recover_key(digest, sig) != expected`.
pub fn assert_recover_key(digest: &Checksum256, sig: &Signature, expected: &PublicKey) {
    let mut sig_ds = DataStream::new(sig.pack_size());
    sig.pack(&mut sig_ds);
    let sig_buf = sig_ds.as_slice();
    let mut pub_ds = DataStream::new(expected.pack_size());
    expected.pack(&mut pub_ds);
    let pub_buf = pub_ds.as_slice();
    // SAFETY: pointers and lengths are valid for the duration of the call.
    unsafe {
        crate::intrinsics::assert_recover_key(
            digest.0.as_ptr(),
            sig_buf.as_ptr(),
            sig_buf.len() as u32,
            pub_buf.as_ptr(),
            pub_buf.len() as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webauthn_public_key_is_structured_and_does_not_consume_following_fields() {
        let key = PublicKey::WebAuthn {
            key: [0x11; 33],
            user_presence: 3,
            rpid: EosioString::from_str("example.com"),
        };
        let trailing = 0x4433_2211u32;
        let mut ds = DataStream::new(key.pack_size() + 4);
        key.try_pack(&mut ds).unwrap();
        trailing.try_pack(&mut ds).unwrap();

        assert_eq!(ds.as_slice()[0], 2);
        assert_eq!(&ds.as_slice()[1..34], &[0x11; 33]);
        assert_eq!(ds.as_slice()[34], 3);
        assert_eq!(ds.as_slice()[35], 11);

        ds.reset();
        let decoded = PublicKey::try_unpack(&mut ds).unwrap();
        assert!(decoded == key);
        assert_eq!(u32::try_unpack(&mut ds).unwrap(), trailing);
    }

    #[test]
    fn webauthn_signature_uses_bytes_and_string_prefixes() {
        let signature = Signature::WebAuthn {
            compact_signature: [0x22; 65],
            auth_data: Bytes(alloc::vec![0x33; 130]),
            client_json: EosioString::from_str("{}"),
        };
        let mut ds = DataStream::new(signature.pack_size());
        signature.try_pack(&mut ds).unwrap();

        assert_eq!(ds.as_slice()[0], 2);
        assert_eq!(&ds.as_slice()[66..68], &[0x82, 0x01]);
        ds.reset();
        assert!(Signature::try_unpack(&mut ds).unwrap() == signature);
        ds.ensure_finished().unwrap();
    }
}
