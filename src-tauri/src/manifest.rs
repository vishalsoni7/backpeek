//! Reading Manifest.db, the index of every file in a backup.
//!
//! Each row of the `Files` table has the file's id (its name on disk), its domain
//! (which app or part of iOS it belongs to), its path on the iPhone, and a `file` blob:
//! an NSKeyedArchiver property list with the size, dates and, for encrypted backups,
//! the file's wrapped encryption key.

use plist::Value;
use rusqlite::Connection;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct FileMeta {
    pub size: u64,
    /// Unix seconds.
    pub modified: i64,
    pub protection_class: Option<u32>,
    pub wrapped_key: Option<Vec<u8>>,
}

pub struct Row {
    pub file_id: String,
    pub domain: String,
    pub relative_path: String,
    pub meta: FileMeta,
}

fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(i) => i.as_signed().or_else(|| i.as_unsigned().map(|u| u as i64)),
        Value::Real(r) => Some(*r as i64),
        _ => None,
    }
}

/// Parse the NSKeyedArchiver blob stored for each file.
pub fn parse_file_blob(blob: &[u8]) -> Option<FileMeta> {
    let root = Value::from_reader(std::io::Cursor::new(blob)).ok()?;
    let dict = root.as_dictionary()?;
    let objects = dict.get("$objects")?.as_array()?;
    let top_uid = dict
        .get("$top")?
        .as_dictionary()?
        .get("root")
        .and_then(|v| v.as_uid())
        .map(|u| u.get() as usize)
        .unwrap_or(1);
    let obj = objects.get(top_uid)?.as_dictionary()?;

    let mut meta = FileMeta {
        size: obj.get("Size").and_then(as_int).unwrap_or(0).max(0) as u64,
        modified: obj
            .get("LastModified")
            .or_else(|| obj.get("Birth"))
            .and_then(as_int)
            .unwrap_or(0),
        protection_class: obj.get("ProtectionClass").and_then(as_int).map(|c| c as u32),
        wrapped_key: None,
    };

    if let Some(uid) = obj.get("EncryptionKey").and_then(|v| v.as_uid()) {
        let data = objects
            .get(uid.get() as usize)
            .and_then(|o| o.as_dictionary())
            .and_then(|d| d.get("NS.data"))
            .and_then(|d| d.as_data());
        // The first 4 bytes repeat the protection class; the wrapped key follows.
        if let Some(d) = data.filter(|d| d.len() > 4) {
            meta.wrapped_key = Some(d[4..].to_vec());
        }
    }
    Some(meta)
}

/// Open a (decrypted) Manifest.db. It is always a private copy, so opening it read-write is fine.
pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let con = Connection::open(path)?;
    con.query_row("SELECT count(*) FROM Files", [], |_| Ok(()))?;
    Ok(con)
}

/// Look up one regular file by domain and path.
pub fn find_file(con: &Connection, domain: &str, path: &str) -> rusqlite::Result<Option<Row>> {
    use rusqlite::OptionalExtension;
    con.query_row(
        "SELECT fileID, domain, relativePath, file FROM Files WHERE flags = 1 AND domain = ? AND relativePath = ?",
        [domain, path],
        |r| {
            let blob: Option<Vec<u8>> = r.get(3)?;
            Ok(Row {
                file_id: r.get(0)?,
                domain: r.get(1)?,
                relative_path: r.get(2)?,
                meta: blob.as_deref().and_then(parse_file_blob).unwrap_or_default(),
            })
        },
    )
    .optional()
}

/// All regular files (flags = 1) whose path ends with one of `extensions` (lowercase, with dot),
/// plus every file under `extra_prefix`.
pub fn query_files(con: &Connection, extensions: &[&str], extra_prefix: &str) -> rusqlite::Result<Vec<Row>> {
    let ext_clause = extensions
        .iter()
        .map(|_| "lower(relativePath) LIKE ?")
        .collect::<Vec<_>>()
        .join(" OR ");
    let sql = format!(
        "SELECT fileID, domain, relativePath, file FROM Files \
         WHERE flags = 1 AND (({ext_clause}) OR relativePath LIKE ?)"
    );
    let mut params: Vec<String> = extensions.iter().map(|e| format!("%{e}")).collect();
    params.push(format!("{extra_prefix}%"));

    let mut stmt = con.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| {
        let blob: Option<Vec<u8>> = r.get(3)?;
        Ok(Row {
            file_id: r.get(0)?,
            domain: r.get(1)?,
            relative_path: r.get(2)?,
            meta: blob.as_deref().and_then(parse_file_blob).unwrap_or_default(),
        })
    })?;
    rows.collect()
}
