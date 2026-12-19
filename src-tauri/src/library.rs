//! An opened backup: its unlocked keys (if encrypted), its catalog of media,
//! and a private temporary folder that is deleted when the backup is closed.

use crate::crypto::{decrypt_file_to, DecryptingReader, Key};
use crate::keybag::{ClassKeys, KeyBag, UnlockError};
use crate::manifest;
use crate::photos;
use crate::thumbcache::ThumbCache;
use crate::media::{self, Catalog, FileRef, MediaItem};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub const TEMP_PREFIX: &str = "backpeek-";

pub struct OpenBackup {
    pub dir: PathBuf,
    keys: Option<ClassKeys>,
    pub temp: TempDir,
    pub catalog: Catalog,
    /// Thumbnails saved between launches (encrypted for encrypted backups).
    pub thumbs: Option<ThumbCache>,
}

#[derive(Debug)]
pub enum OpenError {
    PasswordRequired,
    WrongPassword,
    Other(String),
}

impl From<UnlockError> for OpenError {
    fn from(e: UnlockError) -> Self {
        match e {
            UnlockError::WrongPassword => OpenError::WrongPassword,
            UnlockError::Invalid(m) => OpenError::Other(m),
        }
    }
}

fn other<E: std::fmt::Display>(context: &str) -> impl FnOnce(E) -> OpenError + '_ {
    move |e| OpenError::Other(format!("{context}: {e}"))
}

/// Something we can read a byte range from, and whose length we know.
pub trait Source: Read + Seek + Send {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
impl Source for DecryptingReader {
    fn len(&self) -> u64 {
        DecryptingReader::len(self)
    }
}
pub struct PlainFile(File, u64);
impl Read for PlainFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}
impl Seek for PlainFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.0.seek(pos)
    }
}
impl Source for PlainFile {
    fn len(&self) -> u64 {
        self.1
    }
}

impl OpenBackup {
    /// Open a backup. `password` is needed only for encrypted backups.
    pub fn open(dir: &Path, password: Option<&str>) -> Result<Self, OpenError> {
        let manifest_plist = plist::Value::from_file(dir.join("Manifest.plist"))
            .map_err(other("Couldn't read Manifest.plist"))?;
        let mp = manifest_plist
            .as_dictionary()
            .ok_or_else(|| OpenError::Other("Manifest.plist has an unexpected format".into()))?;
        let encrypted = mp.get("IsEncrypted").and_then(|v| v.as_boolean()).unwrap_or(false);

        let temp = tempfile::Builder::new()
            .prefix(TEMP_PREFIX)
            .tempdir()
            .map_err(other("Couldn't create a temporary folder"))?;
        let manifest_copy = temp.path().join("Manifest.db");

        let keys = if encrypted {
            let password = password.ok_or(OpenError::PasswordRequired)?;
            let keybag_bytes = mp
                .get("BackupKeyBag")
                .and_then(|v| v.as_data())
                .ok_or_else(|| OpenError::Other("Encrypted backup has no keybag".into()))?;
            let keys = KeyBag::parse(keybag_bytes)?.unlock(password)?;

            let mk = mp
                .get("ManifestKey")
                .and_then(|v| v.as_data())
                .filter(|d| d.len() > 4)
                .ok_or_else(|| OpenError::Other("Encrypted backup has no manifest key".into()))?;
            let class = u32::from_le_bytes(mk[..4].try_into().unwrap());
            let manifest_key = keys
                .unwrap(class, &mk[4..])
                .ok_or_else(|| OpenError::Other("Couldn't unwrap the manifest key".into()))?;
            decrypt_file_to(&dir.join("Manifest.db"), &manifest_key, &manifest_copy)
                .map_err(other("Couldn't decrypt Manifest.db"))?;
            Some(keys)
        } else {
            std::fs::copy(dir.join("Manifest.db"), &manifest_copy).map_err(other("Couldn't read Manifest.db"))?;
            None
        };

        let con = manifest::open(&manifest_copy).map_err(other("Couldn't read the backup's file list"))?;
        let mut exts: Vec<&str> = media::PHOTO_EXT.to_vec();
        exts.extend_from_slice(media::VIDEO_EXT);
        let rows = manifest::query_files(&con, &exts, media::IOS_THUMBS_PREFIX)
            .map_err(other("Couldn't read the backup's file list"))?;
        // The Photos library database (and its write-ahead log, which holds recent changes).
        let photos_rows: Vec<_> = [photos::DB_PATH.to_string(), format!("{}-wal", photos::DB_PATH)]
            .iter()
            .filter_map(|p| manifest::find_file(&con, "CameraRollDomain", p).ok().flatten())
            .collect();
        drop(con);
        // The decrypted file list is not needed any more.
        let _ = std::fs::remove_file(&manifest_copy);

        let id = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let thumbs = ThumbCache::new(&id, keys.as_ref().map(|k| &k.passphrase_key));
        let mut backup =
            OpenBackup { dir: dir.to_path_buf(), keys, temp, catalog: media::build_catalog(rows), thumbs };
        backup.load_photos_library(photos_rows);
        Ok(backup)
    }

    /// Read Photos.sqlite if the backup has it. Best effort: without it, BackPeek still works,
    /// just without albums, favorites and media types.
    fn load_photos_library(&mut self, rows: Vec<manifest::Row>) {
        if !rows.iter().any(|r| r.relative_path == photos::DB_PATH) {
            return;
        }
        let dir = self.temp.path().join("photos");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        for r in &rows {
            let ext = if r.relative_path.ends_with("-wal") { "-wal" } else { "" };
            self.catalog.files.insert(r.file_id.clone(), FileRef { ext: String::new(), meta: r.meta.clone() });
            let _ = self.copy_to(&r.file_id, &dir.join(format!("Photos.sqlite{ext}")));
        }
        let path = dir.join("Photos.sqlite");
        let lib = if path.exists() { photos::read(&path).ok() } else { None };
        // Remove the decrypted database copies right away.
        let _ = std::fs::remove_dir_all(&dir);
        for r in &rows {
            self.catalog.files.remove(&r.file_id);
        }
        if let Some(lib) = lib {
            self.catalog.apply_photos_library(lib);
        }
    }

    pub fn details(&self, file_id: &str) -> Option<&photos::Details> {
        self.catalog.details.get(file_id)
    }

    pub fn albums(&self) -> &[photos::Album] {
        &self.catalog.albums
    }

    pub fn encrypted(&self) -> bool {
        self.keys.is_some()
    }

    pub fn items(&self) -> &[MediaItem] {
        &self.catalog.items
    }

    pub fn item(&self, file_id: &str) -> Option<&MediaItem> {
        self.catalog.index.get(file_id).map(|&n| &self.catalog.items[n])
    }

    pub fn file(&self, file_id: &str) -> Option<&FileRef> {
        self.catalog.files.get(file_id)
    }

    fn path_on_disk(&self, file_id: &str) -> Option<PathBuf> {
        let valid = file_id.len() == 40 && file_id.bytes().all(|b| b.is_ascii_hexdigit());
        valid.then(|| self.dir.join(&file_id[..2]).join(file_id))
    }

    fn file_key(&self, file_id: &str) -> io::Result<Option<Key>> {
        let Some(keys) = &self.keys else { return Ok(None) };
        let f = self.file(file_id).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown file"))?;
        let (Some(class), Some(wrapped)) = (f.meta.protection_class, f.meta.wrapped_key.as_ref()) else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "file has no encryption key"));
        };
        keys.unwrap(class, wrapped)
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "couldn't unwrap file key"))
    }

    /// Open a file from the backup for reading (decrypting it on the fly if needed).
    pub fn reader(&self, file_id: &str) -> io::Result<Box<dyn Source>> {
        if self.file(file_id).is_none() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "unknown file"));
        }
        let path = self
            .path_on_disk(file_id)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad file id"))?;
        match self.file_key(file_id)? {
            Some(key) => Ok(Box::new(DecryptingReader::open(&path, &key)?)),
            None => {
                let f = File::open(&path)?;
                let len = f.metadata()?.len();
                Ok(Box::new(PlainFile(f, len)))
            }
        }
    }

    /// Read a whole file into memory (decrypted).
    pub fn read_all(&self, file_id: &str) -> io::Result<Vec<u8>> {
        let mut r = self.reader(file_id)?;
        let mut buf = Vec::with_capacity(r.len() as usize);
        r.read_to_end(&mut buf)?;
        Ok(buf)
    }

    /// For video thumbnails: a file with only the start and end of the video filled in
    /// (where the first frame and the index usually are), the rest left empty. Much faster
    /// than decrypting a whole video. Returns (path, delete-when-done).
    pub fn partial_file_for_tools(&self, file_id: &str, head: u64, tail: u64) -> io::Result<(PathBuf, bool)> {
        if self.keys.is_none() {
            return self.file_for_tools(file_id);
        }
        let ext = self.file(file_id).map(|f| f.ext.clone()).unwrap_or_default();
        let dir = self.temp.path().join("work");
        std::fs::create_dir_all(&dir)?;
        let out = dir.join(format!("{file_id}{ext}"));
        let mut r = self.reader(file_id)?;
        let len = r.len();
        let mut f = File::create(&out)?;
        f.set_len(len)?; // sparse: unwritten parts take no space
        let mut copy = |start: u64, n: u64| -> io::Result<()> {
            use std::io::Write;
            r.seek(SeekFrom::Start(start))?;
            let mut buf = vec![0u8; n as usize];
            r.read_exact(&mut buf)?;
            f.seek(SeekFrom::Start(start))?;
            f.write_all(&buf)
        };
        if len <= head + tail {
            copy(0, len)?;
        } else {
            copy(0, head)?;
            copy(len - tail, tail)?;
        }
        Ok((out, true))
    }

    /// Copy a file out of the backup to `out`.
    pub fn copy_to(&self, file_id: &str, out: &Path) -> io::Result<u64> {
        let mut r = self.reader(file_id)?;
        let tmp = out.with_extension("backpeek-part");
        let mut w = File::create(&tmp)?;
        let n = io::copy(&mut r, &mut w)?;
        drop(w);
        std::fs::rename(&tmp, out)?;
        Ok(n)
    }

    /// A readable path for tools like `sips` that need a real file with an extension.
    /// Unencrypted backups get a symlink; encrypted ones a decrypted copy in the temp folder,
    /// which the caller should delete when done (returned flag = true).
    pub fn file_for_tools(&self, file_id: &str) -> io::Result<(PathBuf, bool)> {
        let ext = self.file(file_id).map(|f| f.ext.clone()).unwrap_or_default();
        let dir = self.temp.path().join("work");
        std::fs::create_dir_all(&dir)?;
        let out = dir.join(format!("{file_id}{ext}"));
        if self.keys.is_some() {
            self.copy_to(file_id, &out)?;
            Ok((out, true))
        } else {
            let src = self
                .path_on_disk(file_id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad file id"))?;
            if !out.exists() {
                #[cfg(unix)]
                std::os::unix::fs::symlink(&src, &out)?;
                #[cfg(not(unix))]
                std::fs::copy(&src, &out)?;
            }
            Ok((out, false))
        }
    }
}

/// A file name that is safe on any disk: odd characters become `_`.
pub fn safe_name(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' })
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_string();
    if cleaned.is_empty() { "file".into() } else { cleaned }
}

/// Delete temp folders left behind if BackPeek was force-quit.
pub fn remove_stale_temp_dirs() {
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with(TEMP_PREFIX) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}
