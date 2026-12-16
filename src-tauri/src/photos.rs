//! Reading the iPhone's Photos library database (`Media/PhotoData/Photos.sqlite`).
//!
//! It gives BackPeek what the Photos app knows about each photo: the real capture date,
//! favorites, hidden and recently deleted items, media types (selfies, Live Photos, portraits,
//! panoramas, screenshots, slo-mo, time-lapse, bursts), size, location, camera details and albums.
//!
//! The schema changes between iOS versions (it is a Core Data store), so every column is
//! looked up first and only used if it exists. Anything missing is simply left out.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Seconds between 1970-01-01 and 2001-01-01 (Core Data's epoch).
const CORE_DATA_EPOCH: f64 = 978_307_200.0;

pub const DB_PATH: &str = "Media/PhotoData/Photos.sqlite";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub original_name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens: Option<String>,
    pub iso: Option<f64>,
    pub aperture: Option<f64>,
    pub shutter_speed: Option<f64>,
    pub focal_length: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Asset {
    /// Unix seconds.
    pub taken: Option<i64>,
    pub favorite: bool,
    pub hidden: bool,
    pub trashed: bool,
    pub types: Vec<&'static str>,
    pub details: Details,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: i64,
    pub title: String,
}

#[derive(Default)]
pub struct PhotosLibrary {
    /// Keyed by "DCIM/100APPLE/IMG_0001.HEIC" (relative to Media/).
    pub assets: HashMap<String, Asset>,
    pub albums: Vec<Album>,
    /// Same key → ids of the albums it is in.
    pub album_members: HashMap<String, Vec<i64>>,
}

fn columns(con: &Connection, table: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    if let Ok(mut stmt) = con.prepare(&format!("PRAGMA table_info(\"{table}\")"))
        && let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1))
    {
        out.extend(rows.flatten());
    }
    out
}

fn table_exists(con: &Connection, table: &str) -> bool {
    con.query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", [table], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

/// "alias.COL" if the column exists, else "NULL".
fn pick(cols: &HashSet<String>, alias: &str, col: &str) -> String {
    if cols.contains(col) { format!("{alias}.{col}") } else { "NULL".into() }
}

fn nonzero(v: Option<f64>) -> Option<f64> {
    v.filter(|x| *x != 0.0)
}

pub fn read(path: &Path) -> rusqlite::Result<PhotosLibrary> {
    let con = Connection::open(path)?;
    let asset_table = if table_exists(&con, "ZASSET") { "ZASSET" } else { "ZGENERICASSET" };
    let a = columns(&con, asset_table);
    if !a.contains("ZDIRECTORY") || !a.contains("ZFILENAME") {
        return Ok(PhotosLibrary::default());
    }

    // Optional joined tables.
    let add_cols = columns(&con, "ZADDITIONALASSETATTRIBUTES");
    let ext_cols = columns(&con, "ZEXTENDEDATTRIBUTES");
    let has_add = add_cols.contains("ZASSET");
    let has_ext = ext_cols.contains("ZASSET");

    let sel = |alias: &str, cols: &HashSet<String>, present: bool, col: &str| {
        if present { pick(cols, alias, col) } else { "NULL".to_string() }
    };
    let fields = [
        pick(&a, "a", "ZDIRECTORY"),                                   // 0
        pick(&a, "a", "ZFILENAME"),                                    // 1
        pick(&a, "a", "ZDATECREATED"),                                 // 2
        pick(&a, "a", "ZKIND"),                                        // 3
        pick(&a, "a", "ZKINDSUBTYPE"),                                 // 4
        pick(&a, "a", "ZFAVORITE"),                                    // 5
        pick(&a, "a", "ZHIDDEN"),                                      // 6
        pick(&a, "a", "ZTRASHEDSTATE"),                                // 7
        pick(&a, "a", "ZLATITUDE"),                                    // 8
        pick(&a, "a", "ZLONGITUDE"),                                   // 9
        pick(&a, "a", "ZWIDTH"),                                       // 10
        pick(&a, "a", "ZHEIGHT"),                                      // 11
        pick(&a, "a", "ZDURATION"),                                    // 12
        pick(&a, "a", "ZDEPTHTYPE"),                                   // 13
        pick(&a, "a", "ZAVALANCHEUUID"),                               // 14
        sel("x", &add_cols, has_add, "ZCAMERACAPTUREDEVICE"),          // 15
        sel("x", &add_cols, has_add, "ZORIGINALFILENAME"),             // 16
        sel("e", &ext_cols, has_ext, "ZCAMERAMAKE"),                   // 17
        sel("e", &ext_cols, has_ext, "ZCAMERAMODEL"),                  // 18
        sel("e", &ext_cols, has_ext, "ZLENSMODEL"),                    // 19
        sel("e", &ext_cols, has_ext, "ZISO"),                          // 20
        sel("e", &ext_cols, has_ext, "ZAPERTURE"),                     // 21
        sel("e", &ext_cols, has_ext, "ZSHUTTERSPEED"),                 // 22
        sel("e", &ext_cols, has_ext, "ZFOCALLENGTH"),                  // 23
        pick(&a, "a", "Z_PK"),                                         // 24
    ];
    let mut sql = format!("SELECT {} FROM {asset_table} a", fields.join(", "));
    if has_add {
        sql.push_str(" LEFT JOIN ZADDITIONALASSETATTRIBUTES x ON x.ZASSET = a.Z_PK");
    }
    if has_ext {
        sql.push_str(" LEFT JOIN ZEXTENDEDATTRIBUTES e ON e.ZASSET = a.Z_PK");
    }

    let mut lib = PhotosLibrary::default();
    let mut key_by_pk: HashMap<i64, String> = HashMap::new();
    {
        let mut stmt = con.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let (Some(dir), Some(file)) = (r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?) else {
                continue;
            };
            let key = format!("{dir}/{file}");
            let f = |i: usize| r.get::<_, Option<f64>>(i).ok().flatten();
            let n = |i: usize| f(i).map(|v| v as i64).unwrap_or(0);
            let s = |i: usize| r.get::<_, Option<String>>(i).ok().flatten().filter(|s| !s.is_empty());

            let kind = n(3); // 0 photo, 1 video
            let subtype = n(4);
            let mut types = Vec::new();
            match subtype {
                1 => types.push("panorama"),
                2 => types.push("live"),
                10 => types.push("screenshot"),
                101 => types.push("slomo"),
                102 => types.push("timelapse"),
                _ => {}
            }
            if kind == 0 && n(13) != 0 {
                types.push("portrait");
            }
            if s(14).is_some() {
                types.push("burst");
            }
            if n(15) == 1 {
                types.push("selfie");
            }

            // Photos uses -180/-180 for "no location".
            let (lat, lon) = (f(8), f(9));
            let located = matches!((lat, lon), (Some(la), Some(lo)) if la.abs() <= 90.0 && lo.abs() <= 180.0 && !(la == 0.0 && lo == 0.0) && la != -180.0);

            let asset = Asset {
                taken: f(2).map(|t| (t + CORE_DATA_EPOCH) as i64),
                favorite: n(5) == 1,
                hidden: n(6) == 1,
                trashed: n(7) == 1,
                types,
                details: Details {
                    original_name: s(16),
                    width: f(10).filter(|w| *w > 0.0).map(|w| w as u32),
                    height: f(11).filter(|h| *h > 0.0).map(|h| h as u32),
                    duration: nonzero(f(12)),
                    latitude: if located { lat } else { None },
                    longitude: if located { lon } else { None },
                    camera_make: s(17),
                    camera_model: s(18),
                    lens: s(19),
                    iso: nonzero(f(20)),
                    aperture: nonzero(f(21)),
                    shutter_speed: nonzero(f(22)),
                    focal_length: nonzero(f(23)),
                },
            };
            if let Ok(Some(pk)) = r.get::<_, Option<i64>>(24) {
                key_by_pk.insert(pk, key.clone());
            }
            lib.assets.insert(key, asset);
        }
    }

    read_albums(&con, &key_by_pk, &mut lib);
    Ok(lib)
}

/// User albums (kind 2) and which assets they contain. The join table's name has
/// version-specific numbers in it (e.g. Z_30ASSETS with columns Z_30ALBUMS / Z_3ASSETS),
/// so it is found by its shape.
fn read_albums(con: &Connection, key_by_pk: &HashMap<i64, String>, lib: &mut PhotosLibrary) {
    let album_cols = columns(con, "ZGENERICALBUM");
    if !album_cols.contains("ZTITLE") || !album_cols.contains("ZKIND") {
        return;
    }
    let trashed = if album_cols.contains("ZTRASHEDSTATE") { "AND COALESCE(ZTRASHEDSTATE, 0) = 0" } else { "" };
    let sql = format!(
        "SELECT Z_PK, ZTITLE FROM ZGENERICALBUM WHERE ZKIND = 2 AND ZTITLE IS NOT NULL AND ZTITLE != '' {trashed} ORDER BY ZTITLE COLLATE NOCASE"
    );
    let Ok(mut stmt) = con.prepare(&sql) else { return };
    if let Ok(rows) = stmt.query_map([], |r| Ok(Album { id: r.get(0)?, title: r.get(1)? })) {
        lib.albums = rows.flatten().collect();
    }
    if lib.albums.is_empty() {
        return;
    }
    let wanted: HashSet<i64> = lib.albums.iter().map(|a| a.id).collect();

    let join_tables: Vec<String> = con
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'Z\\_%ASSETS' ESCAPE '\\'")
        .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0))?.collect())
        .unwrap_or_default();
    for table in join_tables {
        let cols = columns(con, &table);
        let album_col = cols.iter().find(|c| c.starts_with("Z_") && c.ends_with("ALBUMS"));
        let asset_col = cols.iter().find(|c| c.starts_with("Z_") && c.ends_with("ASSETS") && !c.starts_with("Z_FOK"));
        let (Some(album_col), Some(asset_col)) = (album_col, asset_col) else { continue };
        let order = cols.iter().find(|c| c.starts_with("Z_FOK_")).cloned().unwrap_or_else(|| asset_col.clone());
        let sql = format!("SELECT \"{album_col}\", \"{asset_col}\" FROM \"{table}\" ORDER BY \"{order}\"");
        let Ok(mut stmt) = con.prepare(&sql) else { continue };
        let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) else { continue };
        for (album, asset) in rows.flatten() {
            if wanted.contains(&album)
                && let Some(key) = key_by_pk.get(&asset)
            {
                lib.album_members.entry(key.clone()).or_default().push(album);
            }
        }
    }
}
