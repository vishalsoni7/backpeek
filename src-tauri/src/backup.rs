//! Finding local iPhone/iPad backups and reading their basic details.
//!
//! A Finder/iTunes backup is a folder named after the device's UDID that contains:
//! - `Info.plist`     device name, model, iOS version, last backup date
//! - `Manifest.plist` whether the backup is encrypted (and, if so, its keybag)
//! - `Manifest.db`    SQLite index of every file in the backup (encrypted if the backup is)

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    /// Folder name (the device UDID). Used as the backup's id.
    pub id: String,
    pub path: String,
    pub device_name: String,
    pub model: Option<String>,
    pub ios_version: Option<String>,
    /// RFC 3339 timestamp of the last backup, if known.
    pub last_backup: Option<String>,
    pub encrypted: bool,
    /// Total size of the backup folder in bytes is expensive, so it is not computed here.
    pub has_manifest_db: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ScanResult {
    /// Backups were found (possibly an empty list).
    Ok { dir: String, backups: Vec<BackupInfo> },
    /// The backups folder does not exist: no backups were ever made on this Mac.
    NotFound { dir: String },
    /// macOS blocked access: the app needs Full Disk Access.
    PermissionDenied { dir: String },
    /// Anything else.
    Error { dir: String, message: String },
}

/// Where Finder (and iTunes on older macOS) stores backups.
pub fn default_backup_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    if cfg!(target_os = "windows") {
        // iTunes from apple.com uses %APPDATA%; the Microsoft Store version uses %USERPROFILE%\Apple.
        let appdata = dirs::config_dir().unwrap_or_else(|| home.clone());
        let classic = appdata.join("Apple Computer").join("MobileSync").join("Backup");
        if classic.exists() {
            return classic;
        }
        return home.join("Apple").join("MobileSync").join("Backup");
    }
    home.join("Library")
        .join("Application Support")
        .join("MobileSync")
        .join("Backup")
}

/// Total size of a backup folder in bytes (walks every file, so call it off the main thread).
pub fn folder_size(path: &Path) -> u64 {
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
    walk(path)
}

pub fn scan(dir: &Path) -> ScanResult {
    let dir_str = dir.to_string_lossy().to_string();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return ScanResult::NotFound { dir: dir_str };
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return ScanResult::PermissionDenied { dir: dir_str };
        }
        Err(e) => {
            return ScanResult::Error { dir: dir_str, message: e.to_string() };
        }
    };

    let mut backups: Vec<BackupInfo> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("Manifest.plist").exists())
        .map(|p| read_backup(&p))
        .collect();

    // Newest first; backups without a date go last.
    backups.sort_by(|a, b| b.last_backup.cmp(&a.last_backup));
    ScanResult::Ok { dir: dir_str, backups }
}

fn read_backup(path: &Path) -> BackupInfo {
    let id = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let info = plist::Value::from_file(path.join("Info.plist")).ok();
    let info = info.as_ref().and_then(|v| v.as_dictionary());
    let get_str = |key: &str| {
        info.and_then(|d| d.get(key))
            .and_then(|v| v.as_string())
            .map(|s| s.to_string())
    };

    let last_backup = info
        .and_then(|d| d.get("Last Backup Date"))
        .and_then(|v| v.as_date())
        .map(|d| {
            let t: std::time::SystemTime = d.into();
            chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339()
        });

    let encrypted = plist::Value::from_file(path.join("Manifest.plist"))
        .ok()
        .and_then(|v| {
            v.as_dictionary()
                .and_then(|d| d.get("IsEncrypted"))
                .and_then(|v| v.as_boolean())
        })
        .unwrap_or(false);

    BackupInfo {
        device_name: get_str("Device Name")
            .or_else(|| get_str("Display Name"))
            .unwrap_or_else(|| id.chars().take(12).collect()),
        model: get_str("Product Type"),
        ios_version: get_str("Product Version"),
        last_backup,
        encrypted,
        has_manifest_db: path.join("Manifest.db").exists(),
        path: path.to_string_lossy().to_string(),
        id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fake_backup(root: &Path, id: &str, name: &str, encrypted: bool) {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        let mut info = plist::Dictionary::new();
        info.insert("Device Name".into(), name.into());
        info.insert("Product Type".into(), "iPhone13,2".into());
        info.insert(
            "Last Backup Date".into(),
            plist::Value::Date(std::time::SystemTime::now().into()),
        );
        plist::Value::Dictionary(info).to_file_xml(dir.join("Info.plist")).unwrap();
        let mut manifest = plist::Dictionary::new();
        manifest.insert("IsEncrypted".into(), encrypted.into());
        plist::Value::Dictionary(manifest).to_file_xml(dir.join("Manifest.plist")).unwrap();
        std::fs::write(dir.join("Manifest.db"), b"").unwrap();
    }

    #[test]
    fn finds_backups_and_reads_details() {
        let tmp = std::env::temp_dir().join(format!("backpeek-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        write_fake_backup(&tmp, "AAA", "Vishal's iPhone", true);
        write_fake_backup(&tmp, "BBB", "Old iPad", false);
        std::fs::create_dir_all(tmp.join("not-a-backup")).unwrap();

        match scan(&tmp) {
            ScanResult::Ok { backups, .. } => {
                assert_eq!(backups.len(), 2);
                let a = backups.iter().find(|b| b.id == "AAA").unwrap();
                assert_eq!(a.device_name, "Vishal's iPhone");
                assert!(a.encrypted);
                assert_eq!(a.model.as_deref(), Some("iPhone13,2"));
                assert!(a.last_backup.is_some());
                assert!(!backups.iter().find(|b| b.id == "BBB").unwrap().encrypted);
            }
            other => panic!("unexpected {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn missing_folder_is_not_found() {
        let r = scan(Path::new("/definitely/not/here/backpeek"));
        assert!(matches!(r, ScanResult::NotFound { .. }));
    }
}
