// Mirrors the Rust types in src-tauri/src (backup.rs, media.rs, lib.rs)

export interface BackupInfo {
  id: string;
  path: string;
  deviceName: string;
  model: string | null;
  iosVersion: string | null;
  lastBackup: string | null;
  encrypted: boolean;
  hasManifestDb: boolean;
}

export type ScanResult =
  | { kind: "ok"; dir: string; backups: BackupInfo[] }
  | { kind: "notFound"; dir: string }
  | { kind: "permissionDenied"; dir: string }
  | { kind: "error"; dir: string; message: string };

export interface MediaItem {
  id: string;
  name: string;
  path: string;
  source: string;
  kind: "photo" | "video";
  ext: string;
  size: number;
  /** Unix seconds, 0 if unknown */
  ts: number;
  /** The video half of a Live Photo (shown from its photo, not on its own) */
  live: boolean;
  /** For a Live Photo: the file id of its video */
  liveVideo: string | null;
  favorite: boolean;
  hidden: boolean;
  /** In the iPhone's Recently Deleted album */
  trashed: boolean;
  types: MediaType[];
  albums: number[];
  width: number;
  height: number;
  /** Seconds, for videos */
  duration: number;
}

export type MediaType = "live" | "selfie" | "portrait" | "panorama" | "screenshot" | "slomo" | "timelapse" | "burst";

export interface Album {
  id: number;
  title: string;
}

export interface Details {
  originalName: string | null;
  width: number | null;
  height: number | null;
  duration: number | null;
  latitude: number | null;
  longitude: number | null;
  cameraMake: string | null;
  cameraModel: string | null;
  lens: string | null;
  iso: number | null;
  aperture: number | null;
  shutterSpeed: number | null;
  focalLength: number | null;
}

export interface Opened {
  id: string;
  encrypted: boolean;
  items: MediaItem[];
  albums: Album[];
}

export type OpenFailure =
  | { kind: "passwordRequired" }
  | { kind: "wrongPassword" }
  | { kind: "error"; message: string };

export interface ExportResult {
  exported: number;
  failed: string[];
  folder: string;
}
