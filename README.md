<p align="center">
  <img src="docs/icon.png" width="128" alt="BackPeek icon" />
</p>

<h1 align="center">BackPeek</h1>

<p align="center">
  <b>Peek inside your iPhone backups.</b><br/>
  Browse the photos and videos in your Mac's iPhone backups like a gallery — including encrypted backups.<br/>
  Free, open source, and 100% offline.
</p>

<p align="center">
  <a href="https://github.com/vishalsoni7/backpeek/releases/latest"><b>⬇️ Download for Mac</b></a>
  &nbsp;·&nbsp; macOS 11 or newer &nbsp;·&nbsp; Apple Silicon and Intel
</p>

<p align="center">
  <img src="docs/screenshots/library.png" width="860" alt="BackPeek showing an iPhone backup's photos by month, with albums, media types and photos from apps in the sidebar" />
</p>

---

## Why BackPeek?

Finder saves iPhone backups as thousands of files with scrambled names, so you can't just open them. The tools that can read them usually cost $30–$80, and many can't open **encrypted** backups.

BackPeek is:

- **Free and open source** (MIT)
- **Private** — no account, no internet, no tracking. Your backups and your password never leave your Mac.
- **Read-only** — it never changes your backups.
- **Built for photos** — a real gallery with fast scrolling, not a file browser.

## Screenshots

<table>
  <tr>
    <td><img src="docs/screenshots/home.png" alt="Pick a backup, including encrypted ones" /></td>
    <td><img src="docs/screenshots/viewer.png" alt="Viewer with filmstrip and photo details" /></td>
  </tr>
  <tr>
    <td align="center">Pick any backup on your Mac, even encrypted ones</td>
    <td align="center">Swipe through photos; see camera, lens and location</td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/screenshots/select.png" alt="Several photos selected, with Share, Copy and Export buttons" /></td>
  </tr>
  <tr>
    <td colspan="2" align="center">Select photos to share with AirDrop, Messages or Mail, copy, drag out or export them</td>
  </tr>
</table>

<sub>Screenshots use made-up sample photos.</sub>

## Download

Get the latest `.dmg` from [Releases](https://github.com/vishalsoni7/backpeek/releases/latest):

- **Apple Silicon** (M1 and newer): `BackPeek_…_aarch64.dmg`
- **Intel Macs:** `BackPeek_…_x64.dmg`

Not sure which you have? Open  → **About This Mac**. "Chip: Apple M…" means Apple Silicon.

### First launch on Mac

BackPeek is free, so it isn't signed with a paid Apple Developer certificate. The first time you open it, macOS will warn you:

1. Open BackPeek. When macOS says it can't check the app, click **Done**.
2. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to BackPeek.
3. Confirm with **Open**. From now on, BackPeek opens normally.

If macOS says the app is **“damaged”**, it isn't — run this once in Terminal:

```bash
xattr -dr com.apple.quarantine /Applications/BackPeek.app
```

### Allow access to your backups

macOS protects the folder where backups are kept. Give BackPeek **Full Disk Access**:
**System Settings → Privacy & Security → Full Disk Access →** turn on **BackPeek**, then reopen the app. BackPeek shows a button that takes you there.

## Roadmap

- [x] Find backups and show device, date and encryption status
- [x] Photos-style library: sidebar, Years / Months / All Photos, real capture dates
- [x] Favorites, Recently Deleted, Hidden, Media Types (Videos, Selfies, Live Photos, Portrait, Panoramas,
      Slo-mo, Time-lapse, Bursts, Screenshots) and your albums — read from the backup's Photos library
- [x] Photos and videos saved by apps (WhatsApp, Telegram and more)
- [x] Full-screen viewer with Live Photo playback, video, an info panel (camera, lens, exposure, location),
      trackpad swipes and a filmstrip
- [x] Export to a folder
- [x] Encrypted backups (with your backup password), decrypted on the fly
- [x] Fast thumbnails (Apple ImageIO, hardware AES) and smooth scrolling for 50,000+ photos
- [x] Thumbnails saved between launches — encrypted for encrypted backups
- [x] Select several items (⌘-click, Shift-click, ⌘A); Share menu (AirDrop, Messages, Mail…),
      drag to Finder or another app, ⌘C to copy as files
- [ ] Map of where photos were taken
- [ ] Remember password in macOS Keychain (optional)
- [ ] Windows version

## Development

Requirements: [Node.js 20+](https://nodejs.org) and [Rust](https://rustup.rs).

```bash
npm install
npm run tauri dev       # run the app
npm run tauri build     # build BackPeek.app and the .dmg
cd src-tauri && cargo test
# type-check the macOS-only code from Linux or Windows:
RUSTFLAGS="--cfg check_macos" cargo check
```

Project layout:

```
src/                      React + TypeScript UI
  components/             BackupList, UnlockScreen, Library, Sidebar, PhotoGrid, Overview, Viewer
  lib/collections.ts      which items each sidebar collection shows
src-tauri/src/            Rust backend
  backup.rs               finds backups and reads their details
  keybag.rs, crypto.rs    unlocks encrypted backups, decrypts files on the fly
  manifest.rs, media.rs   reads the file list, finds photos and videos
  photos.rs               reads the iPhone's Photos library (dates, albums, media types)
  library.rs              an opened backup and its private temp folder
  server.rs               backpeek:// protocol for thumbnails, photos and video
  imageio.rs              thumbnails with Apple's ImageIO (macOS)
  thumbcache.rs           thumbnails saved between launches (encrypted)
src-tauri/tests/          end-to-end tests against generated test backups
scripts/                  make_test_backups.py (regenerates the test backups)
.github/workflows/        CI and release builds
```

## Privacy and security

- Encrypted files are decrypted in memory as they're shown. Full-size previews of HEIC photos go to a
  private temp folder that's deleted when you close the backup or quit. Items you share, copy or drag
  out are put there too, because other apps need real files.
- Thumbnails are saved in `~/Library/Caches/com.vishalsoni7.backpeek` so reopening is fast. For encrypted
  backups they're encrypted (AES-256) with a key derived from your backup password, and their file names
  are keyed hashes, so they reveal nothing without the password. Delete them any time from the backups screen.
- Your backup password is used once to unlock the backup and is never stored.
- BackPeek makes no network requests.

## Tests

The tests use two small generated backups (one encrypted, password `backpeek-test`) in
`src-tauri/tests/fixtures`. They're created by `scripts/make_test_backups.py`, which also checks them
against the independent [iphone_backup_decrypt](https://github.com/jsharkey13/iphone_backup_decrypt)
library, so BackPeek's decryption is tested against a known-good implementation.

## How releases work

Push a version tag and GitHub Actions builds the Mac apps and creates a draft release:

```bash
git tag v0.1.0 && git push origin v0.1.0
```

## License

[MIT](LICENSE) © Vishal Soni

---

<sub>BackPeek is an independent project and is not affiliated with or endorsed by Apple Inc. iPhone, iTunes and Finder are trademarks of Apple Inc.</sub>
