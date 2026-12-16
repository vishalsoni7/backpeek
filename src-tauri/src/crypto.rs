//! Cryptography used by encrypted iPhone backups.
//!
//! - Every file is AES-256-CBC encrypted with its own key, a zero IV and PKCS#7 padding.
//! - Each file key is wrapped (RFC 3394) with a "protection class" key from the keybag.
//! - Class keys are wrapped with a key derived from the backup password (see `keybag.rs`).
//!
//! Because CBC plaintext block *i* only depends on ciphertext blocks *i* and *i-1*,
//! any byte range of a file can be decrypted without decrypting what comes before it.
//! `DecryptingReader` uses this to stream videos and serve ranges straight from the backup,
//! so no decrypted copies are ever written to disk.

use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::Aes256;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

const BLOCK: u64 = 16;

pub type Key = [u8; 32];

/// RFC 3394 AES key unwrap. Returns `None` if the integrity check fails
/// (which, for the password-derived key, means the password is wrong).
pub fn aes_unwrap(kek: &[u8], wrapped: &[u8]) -> Option<Vec<u8>> {
    if wrapped.len() < 24 || !wrapped.len().is_multiple_of(8) {
        return None;
    }
    let cipher = Aes256::new_from_slice(kek).ok()?;
    let n = wrapped.len() / 8 - 1;
    let mut a = [0u8; 8];
    a.copy_from_slice(&wrapped[..8]);
    let mut r: Vec<[u8; 8]> = wrapped[8..]
        .chunks_exact(8)
        .map(|c| c.try_into().unwrap())
        .collect();

    for j in (0..6).rev() {
        for i in (0..n).rev() {
            let t = (n * j + i + 1) as u64;
            let mut b = [0u8; 16];
            let a_xor = u64::from_be_bytes(a) ^ t;
            b[..8].copy_from_slice(&a_xor.to_be_bytes());
            b[8..].copy_from_slice(&r[i]);
            let mut block = aes::Block::from(b);
            cipher.decrypt_block(&mut block);
            a.copy_from_slice(&block[..8]);
            r[i].copy_from_slice(&block[8..]);
        }
    }
    if a != [0xA6; 8] {
        return None;
    }
    Some(r.concat())
}

pub fn to_key(bytes: &[u8]) -> Option<Key> {
    bytes.try_into().ok()
}

/// Random-access reader that decrypts an AES-256-CBC (zero IV, PKCS#7) file on the fly.
pub struct DecryptingReader {
    file: File,
    cipher: Aes256,
    /// Plaintext length (ciphertext length minus padding).
    len: u64,
    pos: u64,
}

impl DecryptingReader {
    pub fn open(path: &Path, key: &Key) -> io::Result<Self> {
        let file = File::open(path)?;
        let enc_len = file.metadata()?.len();
        if enc_len == 0 || !enc_len.is_multiple_of(BLOCK) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "encrypted file has an invalid length"));
        }
        let cipher = Aes256::new_from_slice(key)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad key length"))?;
        let mut reader = DecryptingReader { file, cipher, len: enc_len, pos: 0 };

        // Work out the padding from the last block.
        let last = reader.decrypt_blocks(enc_len / BLOCK - 1, 1)?;
        let pad = *last.last().unwrap() as u64;
        let valid = (1..=BLOCK).contains(&pad)
            && last[(BLOCK - pad) as usize..].iter().all(|&b| b as u64 == pad);
        if !valid {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid padding (wrong key?)"));
        }
        reader.len = enc_len - pad;
        Ok(reader)
    }

    /// Decrypted size of the file.
    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Decrypt `count` blocks starting at block index `first`.
    fn decrypt_blocks(&mut self, first: u64, count: u64) -> io::Result<Vec<u8>> {
        // We need the ciphertext block before `first` as the CBC chaining value.
        let (read_from, prev_len) = if first == 0 { (0, 0) } else { ((first - 1) * BLOCK, BLOCK) };
        let mut buf = vec![0u8; (prev_len + count * BLOCK) as usize];
        self.file.seek(SeekFrom::Start(read_from))?;
        self.file.read_exact(&mut buf)?;

        // Decrypt all blocks in one call so the CPU's AES instructions can work on
        // several blocks at once (CBC decryption is parallel), then XOR with the
        // previous ciphertext block.
        let cipher_text = &buf[prev_len as usize..];
        let mut blocks: Vec<aes::Block> =
            cipher_text.chunks_exact(16).map(|c| aes::Block::try_from(c).unwrap()).collect();
        self.cipher.decrypt_blocks(&mut blocks);
        let mut out = Vec::with_capacity(cipher_text.len());
        for (i, block) in blocks.iter().enumerate() {
            let prev: &[u8] = if i == 0 {
                if prev_len > 0 { &buf[..16] } else { &[0u8; 16] }
            } else {
                &cipher_text[(i - 1) * 16..i * 16]
            };
            out.extend(block.iter().zip(prev).map(|(p, c)| p ^ c));
        }
        Ok(out)
    }

    /// Read plaintext bytes `[start, start + len)` (clamped to the file size).
    pub fn read_range(&mut self, start: u64, len: u64) -> io::Result<Vec<u8>> {
        if start >= self.len || len == 0 {
            return Ok(Vec::new());
        }
        let end = (start + len).min(self.len);
        let first = start / BLOCK;
        let last = (end - 1) / BLOCK;
        let data = self.decrypt_blocks(first, last - first + 1)?;
        let offset = (start - first * BLOCK) as usize;
        Ok(data[offset..offset + (end - start) as usize].to_vec())
    }
}

impl Read for DecryptingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // Read up to 4 MiB at a time.
        let want = (buf.len() as u64).min(4 << 20);
        let data = self.read_range(self.pos, want)?;
        buf[..data.len()].copy_from_slice(&data);
        self.pos += data.len() as u64;
        Ok(data.len())
    }
}

impl Seek for DecryptingReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new = match pos {
            SeekFrom::Start(p) => p as i128,
            SeekFrom::End(o) => self.len as i128 + o as i128,
            SeekFrom::Current(o) => self.pos as i128 + o as i128,
        };
        if new < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = new as u64;
        Ok(self.pos)
    }
}

/// AES-256-CBC with PKCS#7 padding (used for BackPeek's own thumbnail cache).
pub fn cbc_encrypt(key: &Key, iv: &[u8; 16], data: &[u8]) -> Vec<u8> {
    let cipher = Aes256::new_from_slice(key).expect("32-byte key");
    let pad = 16 - data.len() % 16;
    let mut buf = data.to_vec();
    buf.extend(std::iter::repeat_n(pad as u8, pad));
    let mut prev = *iv;
    for chunk in buf.chunks_exact_mut(16) {
        for (b, p) in chunk.iter_mut().zip(prev) {
            *b ^= p;
        }
        let mut block = aes::Block::try_from(&chunk[..]).unwrap();
        cipher.encrypt_block(&mut block);
        chunk.copy_from_slice(&block);
        prev.copy_from_slice(chunk);
    }
    buf
}

pub fn cbc_decrypt(key: &Key, iv: &[u8; 16], data: &[u8]) -> Option<Vec<u8>> {
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return None;
    }
    let cipher = Aes256::new_from_slice(key).ok()?;
    let mut blocks: Vec<aes::Block> = data.chunks_exact(16).map(|c| aes::Block::try_from(c).unwrap()).collect();
    cipher.decrypt_blocks(&mut blocks);
    let mut out = Vec::with_capacity(data.len());
    for (i, block) in blocks.iter().enumerate() {
        let prev: &[u8] = if i == 0 { iv } else { &data[(i - 1) * 16..i * 16] };
        out.extend(block.iter().zip(prev).map(|(p, c)| p ^ c));
    }
    let pad = *out.last()? as usize;
    if pad == 0 || pad > 16 || !out[out.len() - pad..].iter().all(|&b| b as usize == pad) {
        return None;
    }
    out.truncate(out.len() - pad);
    Some(out)
}

/// Decrypt a whole file to `out` (used for Manifest.db and for exporting).
pub fn decrypt_file_to(src: &Path, key: &Key, out: &Path) -> io::Result<u64> {
    let mut reader = DecryptingReader::open(src, key)?;
    let tmp = out.with_extension("part");
    let mut w = File::create(&tmp)?;
    let n = io::copy(&mut reader, &mut w)?;
    drop(w);
    std::fs::rename(&tmp, out)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3394_test_vector_256() {
        // RFC 3394 section 4.6: wrap 256-bit key data with a 256-bit KEK.
        let kek = hex::decode("000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F").unwrap();
        let wrapped = hex::decode(
            "28C9F404C4B810F4CBCCB35CFB87F8263F5786E2D80ED326CBC7F0E71A99F43BFB988B9B7A02DD21",
        )
        .unwrap();
        let expected = hex::decode("00112233445566778899AABBCCDDEEFF000102030405060708090A0B0C0D0E0F").unwrap();
        assert_eq!(aes_unwrap(&kek, &wrapped).unwrap(), expected);

        let mut bad = wrapped.clone();
        bad[5] ^= 1;
        assert!(aes_unwrap(&kek, &bad).is_none());
    }
}
