//! The `backpeek://` protocol: how the UI loads thumbnails, photos and videos.
//!
//!   backpeek://localhost/thumb/<backup-id>/<file-id>   small preview (JPEG), or 204 if none
//!   backpeek://localhost/view/<backup-id>/<file-id>    full photo in a format the web view can show
//!   backpeek://localhost/raw/<backup-id>/<file-id>     original bytes, with HTTP Range support for video
//!
//! Files are decrypted on the fly; nothing decrypted is written to disk except
//! thumbnails/previews in the backup's private temp folder (deleted when it is closed).

use crate::imageio;
use crate::library::OpenBackup;
use crate::media::{Kind, MediaItem, WEB_IMAGE_EXT};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex};
use tauri::http::{Request, Response, StatusCode};

/// Largest chunk sent for one open-ended range request (keeps memory low for big videos).
const MAX_CHUNK: u64 = 4 * 1024 * 1024;
/// Web images up to this size are used as their own thumbnail.
const SMALL_IMAGE: u64 = 1_500_000;
const THUMB_PX: u32 = 360;
const VIEW_PX: u32 = 2560;
/// How much of a video to decrypt for its thumbnail: the start (first frame) and the end
/// (iPhone videos keep their index there).
/// Videos up to this size are decrypted in full for their thumbnail (fast enough, and
/// Quick Look can then pick any frame).
const FULL_VIDEO_LIMIT: u64 = 64 * 1024 * 1024;
const VIDEO_HEAD: u64 = 16 * 1024 * 1024;
const VIDEO_TAIL: u64 = 4 * 1024 * 1024;

#[derive(Default)]
pub struct AppState {
    pub open: Mutex<HashMap<String, Arc<OpenBackup>>>,
    /// Thumbnail/preview work: as many as the Mac has cores, newest request first.
    images: Scheduler,
    /// Quick Look (video thumbnails) is a separate process; keep it to a few at a time.
    videos: Scheduler,
}

impl AppState {
    pub fn get(&self, id: &str) -> Option<Arc<OpenBackup>> {
        self.open.lock().unwrap().get(id).cloned()
    }
}

/// Runs at most N jobs at once and, when busy, starts the most recently requested job next.
/// While scrolling, the newest requests are for the tiles now on screen; older ones are for
/// tiles that already scrolled away.
#[derive(Default)]
struct Scheduler {
    state: Mutex<(usize, u64, Vec<u64>)>, // (running, next ticket, waiting tickets)
    changed: Condvar,
}
impl Scheduler {
    fn run<T>(&self, limit: usize, f: impl FnOnce() -> T) -> T {
        let mut st = self.state.lock().unwrap();
        let ticket = st.1;
        st.1 += 1;
        st.2.push(ticket);
        loop {
            let newest = st.2.iter().copied().max();
            if st.0 < limit && newest == Some(ticket) {
                break;
            }
            st = self.changed.wait(st).unwrap();
        }
        st.2.retain(|&t| t != ticket);
        st.0 += 1;
        drop(st);
        let out = f();
        self.state.lock().unwrap().0 -= 1;
        self.changed.notify_all();
        out
    }
}

fn cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 12)
}

fn respond(status: StatusCode, content_type: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", content_type)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "private, max-age=3600")
        .body(body)
        .unwrap()
}

fn not_found() -> Response<Vec<u8>> {
    respond(StatusCode::NOT_FOUND, "text/plain", b"not found".to_vec())
}

pub fn mime(ext: &str) -> &'static str {
    match ext {
        ".jpg" | ".jpeg" => "image/jpeg",
        ".png" => "image/png",
        ".gif" => "image/gif",
        ".webp" => "image/webp",
        ".heic" => "image/heic",
        ".heif" => "image/heif",
        ".tif" | ".tiff" => "image/tiff",
        ".dng" => "image/x-adobe-dng",
        ".mov" => "video/quicktime",
        ".mp4" | ".m4v" => "video/mp4",
        ".3gp" => "video/3gpp",
        _ => "application/octet-stream",
    }
}

pub fn handle(state: &AppState, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = request.uri().path().to_string();
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let [kind, backup_id, file_id] = parts.as_slice() else { return not_found() };
    let Some(backup) = state.get(backup_id) else { return not_found() };
    let Some(item) = backup.item(file_id).cloned() else { return not_found() };
    let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);

    match *kind {
        "raw" => serve_file(&backup, &item.id, &item.ext, range.as_deref()),
        "view" => serve_view(state, &backup, &item, range.as_deref()),
        "thumb" => serve_thumb(state, &backup, &item),
        _ => not_found(),
    }
}

/// Parse "bytes=START-END" / "bytes=START-" / "bytes=-SUFFIX".
fn parse_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", suffix) => {
            let n: u64 = suffix.parse().ok()?;
            (len.saturating_sub(n), len.checked_sub(1)?)
        }
        (s, "") => {
            let start: u64 = s.parse().ok()?;
            (start, (start + MAX_CHUNK).min(len) - 1)
        }
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(len.checked_sub(1)?)),
    };
    (start <= end && start < len).then_some((start, end))
}

fn serve_file(backup: &OpenBackup, file_id: &str, ext: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let mut r = match backup.reader(file_id) {
        Ok(r) => r,
        Err(e) => return respond(StatusCode::INTERNAL_SERVER_ERROR, "text/plain", e.to_string().into_bytes()),
    };
    let len = r.len();
    let content_type = mime(ext);

    let (start, end, status) = match range {
        Some(h) => match parse_range(h, len) {
            Some((s, e)) => (s, e, StatusCode::PARTIAL_CONTENT),
            None => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header("Content-Range", format!("bytes */{len}"))
                    .body(Vec::new())
                    .unwrap()
            }
        },
        None => (0, len.saturating_sub(1), StatusCode::OK),
    };

    let mut body = vec![0u8; if len == 0 { 0 } else { (end - start + 1) as usize }];
    if !body.is_empty() && (r.seek(SeekFrom::Start(start)).is_err() || r.read_exact(&mut body).is_err()) {
        return respond(StatusCode::INTERNAL_SERVER_ERROR, "text/plain", b"read failed".to_vec());
    }

    let mut b = Response::builder()
        .status(status)
        .header("Content-Type", content_type)
        .header("Accept-Ranges", "bytes")
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "private, max-age=3600");
    if status == StatusCode::PARTIAL_CONTENT {
        b = b.header("Content-Range", format!("bytes {start}-{end}/{len}"));
    }
    b.body(body).unwrap()
}

fn jpeg(data: Vec<u8>) -> Response<Vec<u8>> {
    respond(StatusCode::OK, "image/jpeg", data)
}

fn serve_view(state: &AppState, backup: &OpenBackup, item: &MediaItem, range: Option<&str>) -> Response<Vec<u8>> {
    if item.kind == Kind::Video || WEB_IMAGE_EXT.contains(&item.ext.as_str()) {
        return serve_file(backup, &item.id, &item.ext, range);
    }
    // HEIC, DNG, TIFF: convert to JPEG so every macOS version can show it.
    let cached = backup.temp.path().join("view").join(format!("{}.jpg", item.id));
    if let Ok(d) = std::fs::read(&cached) {
        return jpeg(d);
    }
    let made = state.images.run(cores(), || {
        backup
            .read_all(&item.id)
            .ok()
            .and_then(|bytes| imageio::make_jpeg(&bytes, VIEW_PX, 0.88))
            .or_else(|| sips_jpeg(backup, &item.id, VIEW_PX))
    });
    match made {
        Some(d) => {
            if let Some(dir) = cached.parent() {
                let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&cached, &d));
            }
            jpeg(d)
        }
        None => serve_file(backup, &item.id, &item.ext, range),
    }
}

fn serve_thumb(state: &AppState, backup: &OpenBackup, item: &MediaItem) -> Response<Vec<u8>> {
    match thumb_bytes(state, backup, item) {
        Some(d) => jpeg(d),
        // Small web images can be their own thumbnail if nothing else worked (e.g. not on a Mac).
        None if item.kind == Kind::Photo && WEB_IMAGE_EXT.contains(&item.ext.as_str()) && item.size <= SMALL_IMAGE => {
            serve_file(backup, &item.id, &item.ext, None)
        }
        // No preview possible: the UI shows a placeholder.
        None => respond(StatusCode::NO_CONTENT, "text/plain", Vec::new()),
    }
}

/// A small JPEG preview of an item, if one can be had.
pub fn thumb_bytes(state: &AppState, backup: &OpenBackup, item: &MediaItem) -> Option<Vec<u8>> {
    // 1. Saved from an earlier launch.
    if let Some(d) = backup.thumbs.as_ref().and_then(|c| c.get(&item.id, item.size, "t")) {
        return Some(d);
    }
    // 2. iOS already made a small preview for many Camera Roll photos.
    if let Some(thumb_id) = &item.ios_thumb
        && let Ok(d) = backup.read_all(thumb_id)
    {
        return Some(d);
    }
    // 3. Make one.
    let made = match item.kind {
        Kind::Photo => state.images.run(cores(), || photo_thumb(backup, item)),
        Kind::Video => state.videos.run(3, || video_thumb(backup, &item.id)),
    }?;
    if let Some(c) = &backup.thumbs {
        c.put(&item.id, item.size, "t", &made);
    }
    Some(made)
}

fn photo_thumb(backup: &OpenBackup, item: &MediaItem) -> Option<Vec<u8>> {
    // In-process with ImageIO: decode at reduced size with the hardware decoder.
    if let Some(d) = backup.read_all(&item.id).ok().and_then(|b| imageio::make_jpeg(&b, THUMB_PX, 0.72)) {
        return Some(d);
    }
    sips_jpeg(backup, &item.id, THUMB_PX)
}

/// Fallback: macOS's `sips` command.
fn sips_jpeg(backup: &OpenBackup, file_id: &str, max_px: u32) -> Option<Vec<u8>> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let (src, temporary) = backup.file_for_tools(file_id).ok()?;
    let out = src.with_extension("sips.jpg");
    let ok = Command::new("sips")
        .args(["-s", "format", "jpeg", "-s", "formatOptions", "75", "-Z", &max_px.to_string()])
        .arg(&src)
        .arg("--out")
        .arg(&out)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if temporary {
        let _ = std::fs::remove_file(&src);
    }
    let data = ok.then(|| std::fs::read(&out).ok()).flatten();
    let _ = std::fs::remove_file(&out);
    data
}

/// Video thumbnails with Quick Look, from a copy with only the start and end of the video.
fn video_thumb(backup: &OpenBackup, file_id: &str) -> Option<Vec<u8>> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let ql_dir: PathBuf = backup.temp.path().join("ql");
    std::fs::create_dir_all(&ql_dir).ok()?;
    let size = backup.file(file_id).map(|f| f.meta.size).unwrap_or(u64::MAX);
    let (src, temporary) = if size <= FULL_VIDEO_LIMIT {
        backup.file_for_tools(file_id).ok()?
    } else {
        backup.partial_file_for_tools(file_id, VIDEO_HEAD, VIDEO_TAIL).ok()?
    };
    let _ = Command::new("qlmanage")
        .args(["-t", "-s", &THUMB_PX.to_string(), "-o"])
        .arg(&ql_dir)
        .arg(&src)
        .output();
    if temporary {
        let _ = std::fs::remove_file(&src);
    }
    let png = ql_dir.join(format!("{}.png", src.file_name()?.to_string_lossy()));
    let bytes = std::fs::read(&png).ok();
    let _ = std::fs::remove_file(&png);
    let bytes = bytes?;
    // Re-encode Quick Look's PNG as a smaller JPEG.
    imageio::make_jpeg(&bytes, THUMB_PX, 0.72).or(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-1", 100), Some((0, 1)));
        assert_eq!(parse_range("bytes=10-", 100), Some((10, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=50-500", 100), Some((50, 99)));
        assert_eq!(parse_range("bytes=100-", 100), None);
        assert_eq!(parse_range("bytes=0-", 10 * 1024 * 1024), Some((0, 4 * 1024 * 1024 - 1)));
    }
}

#[cfg(test)]
mod scheduler_tests {
    use super::Scheduler;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[test]
    fn runs_newest_waiting_job_first_and_respects_limit() {
        let s = Arc::new(Scheduler::default());
        let order = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::new(Mutex::new((0usize, 0usize))); // (now, max seen)

        // Occupy the single slot, then queue jobs 1..=4 in order.
        let blocker = {
            let s = s.clone();
            std::thread::spawn(move || s.run(1, || std::thread::sleep(Duration::from_millis(150))))
        };
        std::thread::sleep(Duration::from_millis(30));
        let mut handles = Vec::new();
        for n in 1..=4 {
            let (s, order, running) = (s.clone(), order.clone(), running.clone());
            handles.push(std::thread::spawn(move || {
                s.run(1, || {
                    let mut r = running.lock().unwrap();
                    r.0 += 1;
                    r.1 = r.1.max(r.0);
                    drop(r);
                    order.lock().unwrap().push(n);
                    std::thread::sleep(Duration::from_millis(10));
                    running.lock().unwrap().0 -= 1;
                })
            }));
            std::thread::sleep(Duration::from_millis(15));
        }
        blocker.join().unwrap();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(*order.lock().unwrap(), vec![4, 3, 2, 1], "newest request first");
        assert_eq!(running.lock().unwrap().1, 1, "never more than the limit at once");
    }
}
