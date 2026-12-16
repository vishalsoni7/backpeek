//! The backup keybag, stored in Manifest.plist as `BackupKeyBag`.
//!
//! It holds the protection-class keys, each wrapped with a key derived from the backup password:
//!   round1 = PBKDF2-HMAC-SHA256(password, DPSL, DPIC iterations)   (≈10 million on real backups)
//!   key    = PBKDF2-HMAC-SHA1(round1, SALT, ITER iterations)
//! The first step is deliberately slow; it is what makes unlocking take a few seconds.

use crate::crypto::{aes_unwrap, to_key, Key};
use std::collections::HashMap;

const WRAP_PASSPHRASE: u32 = 2;
const MAX_DPIC: u32 = 20_000_000;
const MAX_ITER: u32 = 1_000_000;

#[derive(Debug)]
pub enum UnlockError {
    WrongPassword,
    Invalid(String),
}

#[derive(Default, Debug)]
struct ClassEntry {
    clas: Option<u32>,
    wrap: Option<u32>,
    wpky: Option<Vec<u8>>,
}

#[derive(Debug)]
pub struct KeyBag {
    attrs: HashMap<String, Vec<u8>>,
    classes: Vec<ClassEntry>,
}

/// Unlocked class keys, by protection class number.
#[derive(Clone)]
pub struct ClassKeys {
    keys: HashMap<u32, Key>,
    /// The password-derived key. Lets a backup be reopened without the slow step.
    pub passphrase_key: Key,
}

fn be_u32(v: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(v.try_into().ok()?))
}

impl KeyBag {
    pub fn parse(bytes: &[u8]) -> Result<Self, UnlockError> {
        let mut attrs = HashMap::new();
        let mut classes: Vec<ClassEntry> = Vec::new();
        let mut seen_uuid = false;
        let mut seen_wrap = false;
        let mut pos = 0;
        while pos + 8 <= bytes.len() {
            let tag = String::from_utf8_lossy(&bytes[pos..pos + 4]).to_string();
            let len = u32::from_be_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
            let data = bytes
                .get(pos + 8..pos + 8 + len)
                .ok_or_else(|| UnlockError::Invalid("truncated keybag".into()))?
                .to_vec();
            pos += 8 + len;

            match tag.as_str() {
                "UUID" if !seen_uuid => seen_uuid = true, // first UUID belongs to the keybag itself
                "WRAP" if !seen_wrap && classes.is_empty() => seen_wrap = true,
                "UUID" => classes.push(ClassEntry::default()), // each further UUID starts a class
                "CLAS" | "WRAP" | "WPKY" | "KTYP" | "PBKY" => {
                    let entry = classes
                        .last_mut()
                        .ok_or_else(|| UnlockError::Invalid("unexpected keybag layout".into()))?;
                    match tag.as_str() {
                        "CLAS" => entry.clas = be_u32(&data),
                        "WRAP" => entry.wrap = be_u32(&data),
                        "WPKY" => entry.wpky = Some(data),
                        _ => {}
                    }
                }
                _ => {
                    attrs.insert(tag, data);
                }
            }
        }
        Ok(KeyBag { attrs, classes })
    }

    fn attr_u32(&self, name: &str) -> Result<u32, UnlockError> {
        self.attrs
            .get(name)
            .and_then(|v| be_u32(v))
            .ok_or_else(|| UnlockError::Invalid(format!("keybag is missing {name}")))
    }

    fn attr_bytes(&self, name: &str) -> Result<&[u8], UnlockError> {
        self.attrs
            .get(name)
            .map(|v| v.as_slice())
            .ok_or_else(|| UnlockError::Invalid(format!("keybag is missing {name}")))
    }

    /// The slow part: turn the password into the key that unlocks the class keys.
    pub fn derive_passphrase_key(&self, password: &str) -> Result<Key, UnlockError> {
        let dpic = self.attr_u32("DPIC")?;
        let iter = self.attr_u32("ITER")?;
        if dpic == 0 || dpic > MAX_DPIC || iter == 0 || iter > MAX_ITER {
            return Err(UnlockError::Invalid("keybag has unsafe iteration counts".into()));
        }
        let round1: [u8; 32] =
            pbkdf2::pbkdf2_hmac_array::<sha2::Sha256, 32>(password.as_bytes(), self.attr_bytes("DPSL")?, dpic);
        Ok(pbkdf2::pbkdf2_hmac_array::<sha1::Sha1, 32>(&round1, self.attr_bytes("SALT")?, iter))
    }

    pub fn unlock_with_key(&self, passphrase_key: Key) -> Result<ClassKeys, UnlockError> {
        let mut keys = HashMap::new();
        for c in &self.classes {
            let (Some(clas), Some(wrap), Some(wpky)) = (c.clas, c.wrap, c.wpky.as_ref()) else {
                continue;
            };
            if wrap & WRAP_PASSPHRASE == 0 {
                continue;
            }
            let key = aes_unwrap(&passphrase_key, wpky).ok_or(UnlockError::WrongPassword)?;
            keys.insert(clas, to_key(&key).ok_or_else(|| UnlockError::Invalid("bad class key".into()))?);
        }
        if keys.is_empty() {
            return Err(UnlockError::Invalid("keybag contains no keys".into()));
        }
        Ok(ClassKeys { keys, passphrase_key })
    }

    pub fn unlock(&self, password: &str) -> Result<ClassKeys, UnlockError> {
        self.unlock_with_key(self.derive_passphrase_key(password)?)
    }
}

impl ClassKeys {
    /// Unwrap a file's (or the manifest's) key with its protection class key.
    pub fn unwrap(&self, protection_class: u32, wrapped: &[u8]) -> Option<Key> {
        let class_key = self.keys.get(&protection_class)?;
        to_key(&aes_unwrap(class_key, wrapped)?)
    }
}
