//! Sharing selected items with other apps: the macOS Share menu, copying files to the
//! clipboard, and dragging files out of the window.
//!
//! Other apps need real files, so the items are first copied out of the backup (decrypted)
//! into the backup's private temp folder. That folder is deleted when the backup is closed.

use crate::library::{safe_name, OpenBackup};
use crate::server::{self, AppState};
use std::io;
use std::path::PathBuf;

/// Shown while dragging when an item has no preview.
const FALLBACK_ICON: &[u8] = include_bytes!("../icons/128x128.png");

/// Real files for these items, ready to hand to another app. Files made earlier are reused.
pub fn prepare(backup: &OpenBackup, file_ids: &[String]) -> io::Result<Vec<PathBuf>> {
    let root = backup.temp.path().join("share");
    let mut out = Vec::with_capacity(file_ids.len());
    for file_id in file_ids {
        let item = backup
            .item(file_id)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown item"))?;
        // One folder per item, so two photos with the same name don't clash.
        let dir = root.join(file_id);
        let path = dir.join(safe_name(&item.name));
        let ready = std::fs::metadata(&path).map(|m| m.len() == item.size).unwrap_or(false);
        if !ready {
            std::fs::create_dir_all(&dir)?;
            backup.copy_to(file_id, &path)?;
            if item.ts > 0 {
                let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(item.ts as u64);
                std::fs::File::options().write(true).open(&path)?.set_modified(t)?;
            }
        }
        out.push(path);
    }
    Ok(out)
}

/// A small picture of the first item, shown under the pointer while dragging.
pub fn drag_icon(state: &AppState, backup: &OpenBackup, file_id: &str) -> io::Result<PathBuf> {
    let dir = backup.temp.path().join("share");
    std::fs::create_dir_all(&dir)?;
    let thumb = backup.item(file_id).and_then(|item| server::thumb_bytes(state, backup, item));
    let (bytes, ext) = match &thumb {
        Some(d) => (d.as_slice(), "jpg"),
        None => (FALLBACK_ICON, "png"),
    };
    let path = dir.join(format!("drag-{file_id}.{ext}"));
    if !path.exists() {
        std::fs::write(&path, bytes)?;
    }
    Ok(path)
}

/// Where the Share button is in the window, in web (CSS) pixels from the top left.
#[derive(serde::Deserialize, Clone, Copy, Debug)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Anchor;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, ProtocolObject};
    use objc2::AnyThread;
    use objc2_app_kit::{NSPasteboard, NSPasteboardWriting, NSSharingServicePicker, NSView};
    use objc2_foundation::{NSArray, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::path::PathBuf;

    fn file_urls(paths: &[PathBuf]) -> Vec<Retained<NSURL>> {
        paths
            .iter()
            .map(|p| NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy())))
            .collect()
    }

    thread_local! {
        // Keeps the open Share menu alive until the next one replaces it.
        static PICKER: RefCell<Option<Retained<NSSharingServicePicker>>> = const { RefCell::new(None) };
    }

    /// Show the macOS Share menu for these files, next to `anchor`.
    ///
    /// # Safety
    /// `view` must be the window's content view, and this must run on the main thread.
    pub unsafe fn show_share_menu(view: *mut c_void, paths: &[PathBuf], anchor: Anchor) {
        let view: &NSView = unsafe { &*(view as *const NSView) };
        let urls = file_urls(paths);
        let objs: Vec<&AnyObject> = urls.iter().map(|u| -> &AnyObject { u.as_ref() }).collect();
        let items = NSArray::from_slice(&objs);
        let picker = unsafe { NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items) };
        // Web coordinates start at the top; AppKit's start at the bottom unless the view is
        // flipped. Either way, open the menu below the button.
        let (top, edge) = if view.isFlipped() {
            (anchor.y, NSRectEdge::MaxY)
        } else {
            (view.bounds().size.height - anchor.y - anchor.height, NSRectEdge::MinY)
        };
        let rect = NSRect::new(NSPoint::new(anchor.x, top), NSSize::new(anchor.width, anchor.height));
        picker.showRelativeToRect_ofView_preferredEdge(rect, view, edge);
        PICKER.with(|p| *p.borrow_mut() = Some(picker));
    }

    /// Put these files on the clipboard, like Copy in Finder.
    pub fn copy_files(paths: &[PathBuf]) -> bool {
        let writers: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> =
            file_urls(paths).into_iter().map(ProtocolObject::from_retained).collect();
        let array = NSArray::from_retained_slice(&writers);
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        pb.writeObjects(&array)
    }
}

/// Show the Share menu. Must be called on the main thread.
pub fn show_share_menu(window: &tauri::WebviewWindow, paths: &[PathBuf], anchor: Anchor) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let view = window.ns_view().map_err(|e| e.to_string())?;
        unsafe { mac::show_share_menu(view, paths, anchor) };
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, paths, anchor);
        Err("Sharing is only available on a Mac.".into())
    }
}

/// Copy files to the clipboard. Must be called on the main thread.
pub fn copy_files(paths: &[PathBuf]) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if mac::copy_files(paths) { Ok(()) } else { Err("Couldn't copy to the clipboard.".into()) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = paths;
        Err("Copying files is only available on a Mac.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::OpenBackup;
    use std::path::Path;

    #[test]
    fn prepares_real_files_once() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plain").join("00008101-0000TEST0000BEEF");
        if !dir.exists() {
            return;
        }
        let b = OpenBackup::open(&dir, None).unwrap();
        let ids: Vec<String> = b.items().iter().take(2).map(|i| i.id.clone()).collect();
        let paths = prepare(&b, &ids).unwrap();
        assert_eq!(paths.len(), 2);
        for (p, id) in paths.iter().zip(&ids) {
            let item = b.item(id).unwrap();
            assert_eq!(std::fs::read(p).unwrap(), b.read_all(id).unwrap());
            assert_eq!(p.file_name().unwrap().to_string_lossy(), safe_name(&item.name));
        }
        // Second time: same files, not copied again.
        let before = std::fs::metadata(&paths[0]).unwrap().modified().unwrap();
        let again = prepare(&b, &ids).unwrap();
        assert_eq!(again, paths);
        assert_eq!(std::fs::metadata(&paths[0]).unwrap().modified().unwrap(), before);

        let state = AppState::default();
        let icon = drag_icon(&state, &b, &ids[0]).unwrap();
        assert!(std::fs::metadata(icon).unwrap().len() > 0);
    }
}
