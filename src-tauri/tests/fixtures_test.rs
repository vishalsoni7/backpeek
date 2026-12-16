//! End-to-end tests against the generated backups in tests/fixtures
//! (made by scripts/make_test_backups.py and checked against the independent
//! iphone_backup_decrypt library).

use backpeek_lib::library::{OpenBackup, OpenError};
use backpeek_lib::media::Kind;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

const UDID: &str = "00008101-0000TEST0000BEEF";
const PASSWORD: &str = "backpeek-test";

fn fixture(kind: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(kind).join(UDID)
}

fn expected() -> HashMap<String, String> {
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/expected_sha256.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn sha256(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

fn check_catalog(b: &OpenBackup) {
    let names: Vec<&str> = b.items().iter().map(|i| i.name.as_str()).collect();
    // 5 camera roll items + 1 WhatsApp photo. Caches, tiny images, .thumb files,
    // iOS previews, the Photos database and non-media files are left out.
    assert_eq!(names.len(), 6, "{names:?}");
    for n in ["IMG_0001.JPG", "IMG_0002.HEIC", "IMG_0002.MOV", "IMG_0003.MP4", "IMG_0004.PNG", "photo1.jpg"] {
        assert!(names.contains(&n), "missing {n} in {names:?}");
    }
    // Newest first, by the capture date from the Photos library.
    assert_eq!(names[0], "IMG_0004.PNG");
    assert_eq!(names[names.len() - 1], "IMG_0003.MP4");

    let mov = b.items().iter().find(|i| i.name == "IMG_0002.MOV").unwrap();
    assert!(mov.live, "IMG_0002.MOV should be a Live Photo video");
    assert_eq!(mov.kind, Kind::Video);
    assert!(!b.items().iter().find(|i| i.name == "IMG_0003.MP4").unwrap().live);

    let wa = b.items().iter().find(|i| i.name == "photo1.jpg").unwrap();
    assert_eq!(wa.source, "WhatsApp");
    assert_eq!(b.items().iter().find(|i| i.name == "IMG_0001.JPG").unwrap().source, "Camera Roll");

    // iOS's own previews are linked to their photos.
    assert!(b.items().iter().find(|i| i.name == "IMG_0001.JPG").unwrap().ios_thumb.is_some());
    assert!(b.items().iter().find(|i| i.name == "IMG_0002.HEIC").unwrap().ios_thumb.is_some());
    assert!(b.items().iter().find(|i| i.name == "IMG_0003.MP4").unwrap().ios_thumb.is_none());
}

fn check_contents(b: &OpenBackup) {
    let expected = expected();
    for item in b.items() {
        let mut r = b.reader(&item.id).unwrap();
        let mut data = Vec::new();
        r.read_to_end(&mut data).unwrap();
        assert_eq!(&sha256(&data), &expected[&item.id], "contents of {}", item.name);
        assert_eq!(r.len(), data.len() as u64);

        // Random access: every range must match the same slice of the whole file.
        for (start, len) in [(0u64, 1u64), (5, 30), (15, 2), (16, 16), (17, 100), (data.len() as u64 - 3, 50)] {
            r.seek(SeekFrom::Start(start)).unwrap();
            let mut buf = vec![0u8; len as usize];
            let n = r.read(&mut buf).unwrap();
            let end = ((start + len) as usize).min(data.len());
            assert_eq!(&buf[..n], &data[start as usize..end], "range {start}+{len} of {}", item.name);
        }
    }
}

#[test]
fn opens_unencrypted_backup() {
    let b = OpenBackup::open(&fixture("plain"), None).unwrap();
    assert!(!b.encrypted());
    check_catalog(&b);
    check_contents(&b);
}

#[test]
fn opens_encrypted_backup_with_password() {
    let b = OpenBackup::open(&fixture("encrypted"), Some(PASSWORD)).unwrap();
    assert!(b.encrypted());
    check_catalog(&b);
    check_contents(&b);
}

#[test]
fn encrypted_backup_needs_password() {
    assert!(matches!(OpenBackup::open(&fixture("encrypted"), None), Err(OpenError::PasswordRequired)));
}

#[test]
fn wrong_password_is_rejected() {
    assert!(matches!(
        OpenBackup::open(&fixture("encrypted"), Some("not-the-password")),
        Err(OpenError::WrongPassword)
    ));
}

#[test]
fn export_copies_decrypted_files() {
    let b = OpenBackup::open(&fixture("encrypted"), Some(PASSWORD)).unwrap();
    let out = tempfile::tempdir().unwrap();
    let item = b.items().iter().find(|i| i.name == "IMG_0001.JPG").unwrap();
    let path = out.path().join("IMG_0001.JPG");
    b.copy_to(&item.id, &path).unwrap();
    assert_eq!(sha256(&std::fs::read(&path).unwrap()), expected()[&item.id]);
}

#[test]
fn temp_folder_is_removed_when_closed() {
    let b = OpenBackup::open(&fixture("encrypted"), Some(PASSWORD)).unwrap();
    let temp = b.temp.path().to_path_buf();
    assert!(temp.exists());
    // The decrypted Manifest.db must not stay on disk.
    assert!(!temp.join("Manifest.db").exists());
    drop(b);
    assert!(!temp.exists());
}

fn item<'a>(b: &'a OpenBackup, name: &str) -> &'a backpeek_lib::media::MediaItem {
    b.items().iter().find(|i| i.name == name).unwrap()
}

fn check_photos_library(b: &OpenBackup) {
    // Albums: only live user albums; membership includes the change that is only in the WAL.
    let titles: Vec<&str> = b.albums().iter().map(|a| a.title.as_str()).collect();
    assert_eq!(titles, vec!["Holidays"]);
    let holidays = b.albums()[0].id;
    assert_eq!(item(b, "IMG_0001.JPG").albums, vec![holidays]);
    assert_eq!(item(b, "IMG_0002.HEIC").albums, vec![holidays], "album change from Photos.sqlite-wal");

    let selfie = item(b, "IMG_0001.JPG");
    assert!(selfie.favorite && !selfie.hidden && !selfie.trashed);
    assert!(selfie.types.contains(&"selfie"));
    assert_eq!(selfie.ts, 1692095400); // 2023-08-15 10:30 UTC
    assert_eq!((selfie.width, selfie.height), (4032, 3024));
    let d = b.details(&selfie.id).unwrap();
    assert_eq!(d.camera_model.as_deref(), Some("iPhone 12 Pro"));
    assert_eq!(d.latitude, Some(26.9124));
    assert_eq!(d.iso, Some(64.0));

    let live = item(b, "IMG_0002.HEIC");
    assert!(live.types.contains(&"live"));
    let mov = item(b, "IMG_0002.MOV");
    assert_eq!(live.live_video.as_deref(), Some(mov.id.as_str()));
    assert!(mov.live);
    assert_eq!(mov.ts, live.ts, "a Live Photo's video takes its photo's date");
    assert!(b.details(&live.id).unwrap().latitude.is_none(), "-180/-180 means no location");

    let video = item(b, "IMG_0003.MP4");
    assert!(video.trashed);
    assert!(video.types.contains(&"slomo"));
    assert_eq!(video.duration, 12.5);

    let shot = item(b, "IMG_0004.PNG");
    assert!(shot.hidden);
    assert!(shot.types.contains(&"screenshot"));

    // Items from apps aren't in the Photos library.
    let wa = item(b, "photo1.jpg");
    assert!(!wa.favorite && wa.types.is_empty() && wa.albums.is_empty());
}

#[test]
fn reads_photos_library_unencrypted() {
    check_photos_library(&OpenBackup::open(&fixture("plain"), None).unwrap());
}

#[test]
fn reads_photos_library_encrypted() {
    let b = OpenBackup::open(&fixture("encrypted"), Some(PASSWORD)).unwrap();
    check_photos_library(&b);
    // The decrypted Photos database must not stay on disk.
    assert!(!b.temp.path().join("photos").exists());
}
