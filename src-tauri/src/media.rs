//! Turning the backup's file list into a list of photos and videos.

use crate::manifest::{FileMeta, Row};
use crate::photos::{Album, Details, PhotosLibrary};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub const PHOTO_EXT: &[&str] = &[".jpg", ".jpeg", ".png", ".heic", ".heif", ".gif", ".webp", ".dng", ".tiff", ".tif"];
pub const VIDEO_EXT: &[&str] = &[".mov", ".mp4", ".m4v", ".3gp"];
/// Formats every browser engine can show directly.
pub const WEB_IMAGE_EXT: &[&str] = &[".jpg", ".jpeg", ".png", ".gif", ".webp"];

/// iOS keeps small preview images of Camera Roll photos here.
pub const IOS_THUMBS_PREFIX: &str = "Media/PhotoData/Thumbnails/V2/";

/// Photos smaller than this outside the Camera Roll are icons, stickers and app artwork.
const MIN_APP_PHOTO_BYTES: u64 = 15_000;
const SKIP_PATH_PARTS: &[&str] = &["/Caches/", "Library/Caches", "/tmp/", "/Thumbnails/", "/thumbnails/"];

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Photo,
    Video,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub source: String,
    pub kind: Kind,
    pub ext: String,
    pub size: u64,
    /// Unix seconds (0 when unknown).
    pub ts: i64,
    /// The video half of a Live Photo (hidden from the library, played from its photo).
    pub live: bool,
    /// For a Live Photo: the file id of its video.
    pub live_video: Option<String>,
    pub favorite: bool,
    pub hidden: bool,
    /// In the iPhone's Recently Deleted album.
    pub trashed: bool,
    /// Media types: "live", "selfie", "portrait", "panorama", "screenshot", "slomo", "timelapse", "burst".
    pub types: Vec<&'static str>,
    /// Ids of the user albums this item is in.
    pub albums: Vec<i64>,
    pub width: u32,
    pub height: u32,
    /// Seconds, for videos.
    pub duration: f64,
    /// File id of a small preview iOS already made, if the backup has one.
    #[serde(skip)]
    pub ios_thumb: Option<String>,
}

/// What the server needs to know to read any file it may be asked for.
#[derive(Debug, Clone)]
pub struct FileRef {
    pub ext: String,
    pub meta: FileMeta,
}

pub struct Catalog {
    pub items: Vec<MediaItem>,
    pub files: HashMap<String, FileRef>,
    /// File id → position in `items`.
    pub index: HashMap<String, usize>,
    pub albums: Vec<Album>,
    /// Extra details from the Photos library, by file id.
    pub details: HashMap<String, Details>,
}

pub fn extension(path: &str) -> String {
    match path.rsplit_once('.') {
        Some((_, ext)) if !ext.contains('/') => format!(".{}", ext.to_lowercase()),
        _ => String::new(),
    }
}

pub fn source_name(domain: &str, path: &str) -> String {
    const KNOWN: &[(&str, &str)] = &[
        ("CameraRollDomain", "Camera Roll"),
        ("net.whatsapp.WhatsApp", "WhatsApp"),
        ("ph.telegra.Telegraph", "Telegram"),
        ("com.burbn.instagram", "Instagram"),
        ("com.toyopagroup.picaboo", "Snapchat"),
        ("com.facebook.Messenger", "Messenger"),
        ("com.google.photos", "Google Photos"),
        ("com.apple.MobileSMS", "Messages"),
    ];
    if let Some((_, name)) = KNOWN.iter().find(|(key, _)| domain.contains(key)) {
        return name.to_string();
    }
    if path.starts_with("Library/SMS/Attachments") {
        return "Messages".into();
    }
    // AppDomain-com.company.appname → "Appname"
    let tail = domain.split_once('-').map(|(_, t)| t).unwrap_or(domain);
    let tail = tail.strip_prefix("group.").unwrap_or(tail);
    let skip = ["com", "net", "org", "app", "shared", "group", "ios", "apple"];
    let part = tail.split('.').rfind(|p| !skip.contains(p)).unwrap_or(tail);
    let mut c = part.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => domain.to_string(),
    }
}

pub fn build_catalog(rows: Vec<Row>) -> Catalog {
    let mut files = HashMap::new();
    // "DCIM/100APPLE/IMG_0001.HEIC" → (file id, size) of the largest preview iOS made for it.
    let mut ios_thumbs: HashMap<String, (String, u64)> = HashMap::new();
    let mut items = Vec::new();

    for row in rows {
        let ext = extension(&row.relative_path);
        files.insert(row.file_id.clone(), FileRef { ext: ext.clone(), meta: row.meta.clone() });

        if let Some(rest) = row.relative_path.strip_prefix(IOS_THUMBS_PREFIX) {
            if let (true, Some((original, _))) = (ext == ".jpg" || ext == ".jpeg", rest.rsplit_once('/')) {
                let e = ios_thumbs.entry(original.to_string()).or_insert((row.file_id.clone(), 0));
                if row.meta.size >= e.1 {
                    *e = (row.file_id.clone(), row.meta.size);
                }
            }
            continue;
        }

        let kind = if PHOTO_EXT.contains(&ext.as_str()) {
            Kind::Photo
        } else if VIDEO_EXT.contains(&ext.as_str()) {
            Kind::Video
        } else {
            continue;
        };
        if SKIP_PATH_PARTS.iter().any(|p| row.relative_path.contains(p)) {
            continue;
        }
        let camera_roll = row.domain == "CameraRollDomain";
        if kind == Kind::Photo && !camera_roll && row.meta.size < MIN_APP_PHOTO_BYTES {
            continue;
        }

        items.push(MediaItem {
            name: row.relative_path.rsplit('/').next().unwrap_or(&row.relative_path).to_string(),
            source: source_name(&row.domain, &row.relative_path),
            id: row.file_id,
            kind,
            ext,
            size: row.meta.size,
            ts: row.meta.modified,
            live: false,
            live_video: None,
            favorite: false,
            hidden: false,
            trashed: false,
            types: Vec::new(),
            albums: Vec::new(),
            width: 0,
            height: 0,
            duration: 0.0,
            ios_thumb: None,
            path: row.relative_path,
        });
    }

    // Live Photos: a video with the same name as a photo in the same folder.
    let photo_stems: HashSet<String> = items
        .iter()
        .filter(|i| i.kind == Kind::Photo)
        .map(|i| stem(&i.path))
        .collect();
    let mut live_videos: HashMap<String, String> = HashMap::new();
    for item in &mut items {
        if item.kind == Kind::Video && photo_stems.contains(&stem(&item.path)) {
            item.live = true;
            live_videos.insert(stem(&item.path), item.id.clone());
        }
        if let Some(rel) = item.path.strip_prefix("Media/") {
            item.ios_thumb = ios_thumbs.get(rel).map(|(id, _)| id.clone());
        }
    }
    for item in &mut items {
        if item.kind == Kind::Photo
            && let Some(video) = live_videos.get(&stem(&item.path))
        {
            item.live_video = Some(video.clone());
            item.types.push("live");
        }
    }

    let mut catalog = Catalog {
        items,
        files,
        index: HashMap::new(),
        albums: Vec::new(),
        details: HashMap::new(),
    };
    catalog.sort();
    catalog
}

impl Catalog {
    /// Newest first, and rebuild the id index.
    fn sort(&mut self) {
        self.items.sort_by(|a, b| b.ts.cmp(&a.ts).then_with(|| b.path.cmp(&a.path)));
        self.index = self.items.iter().enumerate().map(|(n, i)| (i.id.clone(), n)).collect();
    }

    /// Add what the iPhone's Photos library knows: real dates, favorites, media types, albums.
    pub fn apply_photos_library(&mut self, lib: PhotosLibrary) {
        for item in &mut self.items {
            let Some(key) = item.path.strip_prefix("Media/") else { continue };
            if let Some(albums) = lib.album_members.get(key) {
                item.albums = albums.clone();
            }
            let Some(asset) = lib.assets.get(key) else { continue };
            if let Some(t) = asset.taken {
                item.ts = t;
            }
            item.favorite = asset.favorite;
            item.hidden = asset.hidden;
            item.trashed = asset.trashed;
            for t in &asset.types {
                if !item.types.contains(t) {
                    item.types.push(t);
                }
            }
            let d = &asset.details;
            item.width = d.width.unwrap_or(0);
            item.height = d.height.unwrap_or(0);
            item.duration = d.duration.unwrap_or(0.0);
            self.details.insert(item.id.clone(), d.clone());
        }
        // A Live Photo's video follows its photo (date and status).
        let by_id: HashMap<String, (i64, bool, bool)> = self
            .items
            .iter()
            .filter_map(|i| i.live_video.as_ref().map(|v| (v.clone(), (i.ts, i.hidden, i.trashed))))
            .collect();
        for item in &mut self.items {
            if let Some((ts, hidden, trashed)) = by_id.get(&item.id) {
                item.ts = *ts;
                item.hidden = *hidden;
                item.trashed = *trashed;
            }
        }
        self.albums = lib.albums;
        self.sort();
    }
}

fn stem(path: &str) -> String {
    path.rsplit_once('.').map(|(s, _)| s).unwrap_or(path).to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_names() {
        assert_eq!(source_name("CameraRollDomain", "Media/DCIM/x.jpg"), "Camera Roll");
        assert_eq!(source_name("AppDomainGroup-group.net.whatsapp.WhatsApp.shared", "x"), "WhatsApp");
        assert_eq!(source_name("AppDomain-com.example.someapp", "x"), "Someapp");
        assert_eq!(source_name("MediaDomain", "Library/SMS/Attachments/a.jpg"), "Messages");
    }

    #[test]
    fn extensions() {
        assert_eq!(extension("Media/DCIM/100APPLE/IMG_1.HEIC"), ".heic");
        assert_eq!(extension("folder.with.dots/file"), "");
    }
}
