pub mod backup;
pub mod crypto;
pub mod imageio;
pub mod keybag;
pub mod library;
pub mod manifest;
pub mod media;
pub mod photos;
pub mod server;
pub mod share;
pub mod thumbcache;

use library::{safe_name, OpenBackup, OpenError};
use media::MediaItem;
use serde::Serialize;
use server::AppState;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

/// Scan a folder for backups. With no folder given, uses the default Finder/iTunes location.
#[tauri::command]
fn list_backups(dir: Option<String>) -> backup::ScanResult {
    let dir = dir.map(PathBuf::from).unwrap_or_else(backup::default_backup_dir);
    backup::scan(&dir)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Opened {
    id: String,
    encrypted: bool,
    items: Vec<MediaItem>,
    albums: Vec<photos::Album>,
}

impl Opened {
    fn from(id: String, b: &OpenBackup) -> Self {
        Opened { id, encrypted: b.encrypted(), items: b.items().to_vec(), albums: b.albums().to_vec() }
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum OpenFailure {
    PasswordRequired,
    WrongPassword,
    Error { message: String },
}

/// Open a backup and list its photos and videos. Encrypted backups need `password`.
/// Runs off the main thread: unlocking takes a few seconds by design.
#[tauri::command]
async fn open_backup(
    state: State<'_, AppState>,
    path: String,
    password: Option<String>,
) -> Result<Opened, OpenFailure> {
    let dir = PathBuf::from(&path);
    if !dir.join("Manifest.plist").exists() {
        return Err(OpenFailure::Error { message: "That folder isn't an iPhone backup.".into() });
    }
    let id = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();

    if let Some(b) = state.get(&id) {
        return Ok(Opened::from(id, &b));
    }

    let opened = tauri::async_runtime::spawn_blocking(move || OpenBackup::open(&dir, password.as_deref()))
        .await
        .map_err(|e| OpenFailure::Error { message: e.to_string() })?;

    match opened {
        Ok(b) => {
            let b = Arc::new(b);
            let result = Opened::from(id.clone(), &b);
            state.open.lock().unwrap().insert(id, b);
            Ok(result)
        }
        Err(OpenError::PasswordRequired) => Err(OpenFailure::PasswordRequired),
        Err(OpenError::WrongPassword) => Err(OpenFailure::WrongPassword),
        Err(OpenError::Other(message)) => Err(OpenFailure::Error { message }),
    }
}

/// Size of a backup on disk, in bytes.
#[tauri::command]
async fn backup_size(path: String) -> u64 {
    let path = PathBuf::from(path);
    if !path.join("Manifest.plist").exists() {
        return 0;
    }
    tauri::async_runtime::spawn_blocking(move || backup::folder_size(&path)).await.unwrap_or(0)
}

/// Camera, lens, size and location for one item (from the Photos library), if known.
#[tauri::command]
fn item_details(state: State<'_, AppState>, id: String, file_id: String) -> Option<photos::Details> {
    state.get(&id).and_then(|b| b.details(&file_id).cloned())
}

/// Space used by saved thumbnails, in bytes.
#[tauri::command]
async fn thumb_cache_size() -> u64 {
    tauri::async_runtime::spawn_blocking(thumbcache::total_size).await.unwrap_or(0)
}

/// Delete all saved thumbnails.
#[tauri::command]
fn clear_thumb_cache() -> Result<(), String> {
    thumbcache::clear().map_err(|e| e.to_string())
}

/// Close a backup: forgets its keys and deletes its temp folder.
#[tauri::command]
fn close_backup(state: State<'_, AppState>, id: String) {
    state.open.lock().unwrap().remove(&id);
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ExportProgress {
    done: usize,
    total: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportResult {
    exported: usize,
    failed: Vec<String>,
    folder: String,
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (name.to_string(), String::new()),
    };
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

/// Copy the given items (decrypted) into `dest/<Device> export/<Source>/`.
#[tauri::command]
async fn export_media(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    file_ids: Vec<String>,
    dest: String,
    device_name: String,
) -> Result<ExportResult, String> {
    let backup = state.get(&id).ok_or("This backup isn't open any more.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
        let root = unique_path(Path::new(&dest), &safe_name(&format!("{device_name} export {stamp}")));
        std::fs::create_dir_all(&root).map_err(|e| format!("Couldn't create the export folder: {e}"))?;

        let total = file_ids.len();
        let mut exported = 0;
        let mut failed = Vec::new();
        for (n, file_id) in file_ids.iter().enumerate() {
            let Some(item) = backup.item(file_id) else { continue };
            let folder = root.join(safe_name(&item.source));
            let result = std::fs::create_dir_all(&folder)
                .and_then(|_| {
                    let out = unique_path(&folder, &safe_name(&item.name));
                    backup.copy_to(file_id, &out).map(|_| out)
                })
                .and_then(|out| {
                    if item.ts > 0 {
                        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(item.ts as u64);
                        std::fs::File::options().write(true).open(&out)?.set_modified(t)?;
                    }
                    Ok(())
                });
            match result {
                Ok(()) => exported += 1,
                Err(e) => failed.push(format!("{}: {e}", item.name)),
            }
            if n % 10 == 0 || n + 1 == total {
                let _ = app.emit("export-progress", ExportProgress { done: n + 1, total });
            }
        }
        Ok(ExportResult { exported, failed, folder: root.to_string_lossy().to_string() })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Prepared {
    paths: Vec<String>,
    icon: String,
}

fn to_strings(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| p.to_string_lossy().to_string()).collect()
}

/// Copy items out of the backup as real files (for dragging them to another app),
/// plus a preview picture to show while dragging.
#[tauri::command]
async fn prepare_files(app: tauri::AppHandle, id: String, file_ids: Vec<String>) -> Result<Prepared, String> {
    let backup = app.state::<AppState>().get(&id).ok_or("This backup isn't open any more.")?;
    let first = file_ids.first().cloned().ok_or("Nothing selected.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let paths = share::prepare(&backup, &file_ids).map_err(|e| format!("Couldn't prepare the files: {e}"))?;
        let icon = share::drag_icon(&app.state::<AppState>(), &backup, &first).map_err(|e| e.to_string())?;
        Ok(Prepared { paths: to_strings(&paths), icon: icon.to_string_lossy().to_string() })
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn prepared_paths(state: &AppState, id: &str, file_ids: Vec<String>) -> Result<Vec<PathBuf>, String> {
    let backup = state.get(id).ok_or("This backup isn't open any more.")?;
    tauri::async_runtime::spawn_blocking(move || share::prepare(&backup, &file_ids))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("Couldn't prepare the files: {e}"))
}

/// Open the macOS Share menu (AirDrop, Messages, Mail…) for these items, below `anchor`.
#[tauri::command]
async fn share_files(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: String,
    file_ids: Vec<String>,
    anchor: share::Anchor,
) -> Result<(), String> {
    let paths = prepared_paths(&state, &id, file_ids).await?;
    let (tx, rx) = std::sync::mpsc::channel();
    let w = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = tx.send(share::show_share_menu(&w, &paths, anchor));
        })
        .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

/// Put these items on the clipboard as files, ready to paste in Finder, Mail and so on.
#[tauri::command]
async fn copy_files(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    file_ids: Vec<String>,
) -> Result<(), String> {
    let paths = prepared_paths(&state, &id, file_ids).await?;
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(share::copy_files(&paths));
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    library::remove_stale_temp_dirs();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_drag::init())
        .manage(AppState::default())
        .register_asynchronous_uri_scheme_protocol("backpeek", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || {
                let state = app.state::<AppState>();
                responder.respond(server::handle(&state, &request));
            });
        })
        .invoke_handler(tauri::generate_handler![list_backups, open_backup, close_backup, export_media, item_details, backup_size, thumb_cache_size, clear_thumb_cache, prepare_files, share_files, copy_files])
        .build(tauri::generate_context!())
        .expect("error while starting BackPeek")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // Forget keys and delete every temp folder before quitting.
                app.state::<AppState>().open.lock().unwrap().clear();
            }
        });
}
