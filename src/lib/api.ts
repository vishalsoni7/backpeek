import { startDrag } from "@crabnebula/tauri-plugin-drag";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import type { Details, ExportResult, Opened, OpenFailure, ScanResult } from "./types";

export const listBackups = (dir?: string) => invoke<ScanResult>("list_backups", { dir: dir ?? null });

export type OpenResult = { ok: true; opened: Opened } | { ok: false; failure: OpenFailure };

export async function openBackup(path: string, password?: string): Promise<OpenResult> {
  try {
    const opened = await invoke<Opened>("open_backup", { path, password: password ?? null });
    return { ok: true, opened };
  } catch (e) {
    const failure =
      typeof e === "object" && e !== null && "kind" in e
        ? (e as OpenFailure)
        : ({ kind: "error", message: String(e) } as OpenFailure);
    return { ok: false, failure };
  }
}

export const itemDetails = (id: string, fileId: string) =>
  invoke<Details | null>("item_details", { id, fileId });

export const openInMaps = (lat: number, lon: number) =>
  openUrl(`https://maps.apple.com/?ll=${lat},${lon}&q=Photo%20location`);

export const backupSize = (path: string) => invoke<number>("backup_size", { path });

export const thumbCacheSize = () => invoke<number>("thumb_cache_size");
export const clearThumbCache = () => invoke<void>("clear_thumb_cache");

export const closeBackup = (id: string) => invoke<void>("close_backup", { id });

export async function chooseFolder(title: string): Promise<string | null> {
  const picked = await openDialog({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

export async function exportMedia(
  id: string,
  fileIds: string[],
  dest: string,
  deviceName: string,
  onProgress: (done: number, total: number) => void,
): Promise<ExportResult> {
  const unlisten = await listen<{ done: number; total: number }>("export-progress", (e) =>
    onProgress(e.payload.done, e.payload.total),
  );
  try {
    return await invoke<ExportResult>("export_media", { id, fileIds, dest, deviceName });
  } finally {
    unlisten();
  }
}

/** Where a button is on screen, for placing the Share menu next to it. */
export type Anchor = { x: number; y: number; width: number; height: number };

export const anchorOf = (el: Element): Anchor => {
  const r = el.getBoundingClientRect();
  return { x: r.left, y: r.top, width: r.width, height: r.height };
};

/** Copies items out of the backup as real files, ready to drag to another app. */
export const prepareFiles = (id: string, fileIds: string[]) =>
  invoke<{ paths: string[]; icon: string }>("prepare_files", { id, fileIds });

/** Opens the macOS Share menu (AirDrop, Messages, Mail…) for these items. */
export const shareFiles = (id: string, fileIds: string[], anchor: Anchor) =>
  invoke<void>("share_files", { id, fileIds, anchor });

/** Puts these items on the clipboard as files, ready to paste in Finder or another app. */
export const copyFiles = (id: string, fileIds: string[]) => invoke<void>("copy_files", { id, fileIds });

/** Starts dragging files out of the window. Only works while the mouse button is held down. */
export const dragFiles = (paths: string[], icon: string) => startDrag({ item: paths, icon });

export const revealInFinder = (path: string) => revealItemInDir(path);

/** Opens System Settings → Privacy & Security → Full Disk Access. */
export const openFullDiskAccessSettings = () =>
  openUrl("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles");

// Custom protocol URLs: backpeek://localhost on macOS/Linux, http://backpeek.localhost on Windows.
const PROTOCOL_BASE = navigator.userAgent.includes("Windows")
  ? "http://backpeek.localhost"
  : "backpeek://localhost";

export const thumbUrl = (backupId: string, fileId: string) => `${PROTOCOL_BASE}/thumb/${backupId}/${fileId}`;
export const viewUrl = (backupId: string, fileId: string) => `${PROTOCOL_BASE}/view/${backupId}/${fileId}`;
export const rawUrl = (backupId: string, fileId: string) => `${PROTOCOL_BASE}/raw/${backupId}/${fileId}`;
