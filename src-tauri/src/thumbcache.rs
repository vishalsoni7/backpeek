//! Thumbnails saved between launches, so reopening a backup is fast.
//!
//! Stored in the user's cache folder (~/Library/Caches/com.vishalsoni7.backpeek/thumbs).
//! For encrypted backups every thumbnail is encrypted (AES-256) with a key derived from the
//! backup password, and file names are keyed hashes — so the cache reveals nothing without
//! the password. The cache can be cleared from the app at any time.

use crate::crypto::{cbc_decrypt, cbc_encrypt, Key};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const VERSION: &str = "v1";

pub fn root() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("com.vishalsoni7.backpeek").join("thumbs"))
}

pub struct ThumbCache {
    dir: PathBuf,
    key: Option<Key>,
}

fn sha(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

impl ThumbCache {
    /// `secret` is the backup's password-derived key for encrypted backups, `None` otherwise.
    pub fn new(backup_id: &str, secret: Option<&Key>) -> Option<Self> {
        let key = secret.map(|s| sha(&[s, b"backpeek-thumbnail-cache-v1"]));
        // Different folder for encrypted and plain caches of the same device id.
        let folder = match &key {
            Some(k) => hex::encode(&sha(&[k, backup_id.as_bytes()])[..12]),
            None => backup_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect(),
        };
        Some(ThumbCache { dir: root()?.join(VERSION).join(folder), key })
    }

    #[cfg(test)]
    pub fn at(dir: &Path, secret: Option<&Key>) -> Self {
        ThumbCache { dir: dir.to_path_buf(), key: secret.map(|s| sha(&[s, b"backpeek-thumbnail-cache-v1"])) }
    }

    /// `variant` separates sizes ("t" thumbnail); `size` is the source file's size, so an
    /// updated backup with a changed file gets a fresh thumbnail.
    fn path(&self, file_id: &str, size: u64, variant: &str) -> PathBuf {
        let name = match &self.key {
            Some(k) => hex::encode(&sha(&[k, file_id.as_bytes(), &size.to_le_bytes(), variant.as_bytes()])[..20]),
            None => format!("{file_id}-{size}-{variant}"),
        };
        self.dir.join(&name[..2]).join(name)
    }

    fn iv(&self, key: &Key, file_id: &str, size: u64, variant: &str) -> [u8; 16] {
        let h = sha(&[key, b"iv", file_id.as_bytes(), &size.to_le_bytes(), variant.as_bytes()]);
        h[..16].try_into().unwrap()
    }

    pub fn get(&self, file_id: &str, size: u64, variant: &str) -> Option<Vec<u8>> {
        let data = std::fs::read(self.path(file_id, size, variant)).ok()?;
        match &self.key {
            Some(k) => cbc_decrypt(k, &self.iv(k, file_id, size, variant), &data),
            None => Some(data),
        }
    }

    pub fn put(&self, file_id: &str, size: u64, variant: &str, jpeg: &[u8]) {
        let path = self.path(file_id, size, variant);
        let Some(parent) = path.parent() else { return };
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
        let data = match &self.key {
            Some(k) => cbc_encrypt(k, &self.iv(k, file_id, size, variant), jpeg),
            None => jpeg.to_vec(),
        };
        let tmp = path.with_extension("part");
        if std::fs::write(&tmp, data).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Total size of all saved thumbnails, in bytes.
pub fn total_size() -> u64 {
    fn walk(p: &Path) -> u64 {
        std::fs::read_dir(p)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| match e.file_type() {
                        Ok(t) if t.is_dir() => walk(&e.path()),
                        Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
                        Err(_) => 0,
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    root().map(|r| walk(&r)).unwrap_or(0)
}

pub fn clear() -> std::io::Result<()> {
    match root() {
        Some(r) if r.exists() => std::fs::remove_dir_all(r),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_cache_round_trip_and_privacy() {
        let dir = tempfile::tempdir().unwrap();
        let secret = [9u8; 32];
        let cache = ThumbCache::at(dir.path(), Some(&secret));
        let jpeg = b"\xff\xd8 pretend this is a jpeg \xff\xd9".to_vec();
        cache.put("abc123", 42, "t", &jpeg);
        assert_eq!(cache.get("abc123", 42, "t").unwrap(), jpeg);
        // A changed source file (different size) is a cache miss.
        assert!(cache.get("abc123", 43, "t").is_none());

        // Nothing on disk is readable without the key: not the contents, not the file id.
        let stored: Vec<_> = walkdir(dir.path());
        assert_eq!(stored.len(), 1);
        let (name, bytes) = &stored[0];
        assert!(!name.contains("abc123"));
        assert!(bytes.windows(7).all(|w| w != b"pretend"));

        // A different password can't read it.
        let other = ThumbCache::at(dir.path(), Some(&[1u8; 32]));
        assert!(other.get("abc123", 42, "t").is_none());
    }

    #[test]
    fn plain_cache_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let cache = ThumbCache::at(dir.path(), None);
        cache.put("ff00", 1, "t", b"jpeg");
        assert_eq!(cache.get("ff00", 1, "t").unwrap(), b"jpeg");
    }

    fn walkdir(p: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(p).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                out.extend(walkdir(&e.path()));
            } else {
                out.push((e.file_name().to_string_lossy().to_string(), std::fs::read(e.path()).unwrap()));
            }
        }
        out
    }
}
