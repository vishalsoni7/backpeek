import { useCallback, useEffect, useState } from "react";
import { BackupList } from "./components/BackupList";
import { Library } from "./components/Library";
import { UnlockScreen } from "./components/UnlockScreen";
import { Viewer } from "./components/Viewer";
import { chooseFolder, closeBackup, exportMedia, listBackups, openBackup, revealInFinder } from "./lib/api";
import type { BackupInfo, MediaItem, Opened, ScanResult } from "./lib/types";
import "./App.css";

type Screen =
  | { name: "home" }
  | { name: "unlock"; backup: BackupInfo; busy: boolean; error: string | null }
  | { name: "opening"; backup: BackupInfo }
  | { name: "gallery"; backup: BackupInfo; opened: Opened };

type Toast = { text: string; folder?: string } | null;

export default function App() {
  const [scan, setScan] = useState<ScanResult | null>(null);
  const [scanning, setScanning] = useState(true);
  const [screen, setScreen] = useState<Screen>({ name: "home" });
  const [viewer, setViewer] = useState<{ items: MediaItem[]; index: number } | null>(null);
  const [toast, setToast] = useState<Toast>(null);
  const [error, setError] = useState<string | null>(null);

  const rescan = useCallback(async () => {
    setScanning(true);
    try {
      setScan(await listBackups());
    } catch (e) {
      setScan({ kind: "error", dir: "", message: String(e) });
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    rescan();
  }, [rescan]);

  const chooseBackupFolder = async () => {
    const dir = await chooseFolder("Choose the folder that contains your backups");
    if (!dir) return;
    setScanning(true);
    try {
      setScan(await listBackups(dir));
    } finally {
      setScanning(false);
    }
  };

  const open = async (backup: BackupInfo, password?: string) => {
    setError(null);
    if (backup.encrypted && !password) {
      setScreen({ name: "unlock", backup, busy: false, error: null });
      return;
    }
    setScreen(backup.encrypted ? { name: "unlock", backup, busy: true, error: null } : { name: "opening", backup });
    const r = await openBackup(backup.path, password);
    if (r.ok) {
      setScreen({ name: "gallery", backup, opened: r.opened });
    } else if (r.failure.kind === "wrongPassword") {
      setScreen({ name: "unlock", backup, busy: false, error: "That password didn't work. Check it and try again." });
    } else if (r.failure.kind === "passwordRequired") {
      setScreen({ name: "unlock", backup, busy: false, error: null });
    } else if (backup.encrypted) {
      setScreen({ name: "unlock", backup, busy: false, error: r.failure.message });
    } else {
      setScreen({ name: "home" });
      setError(r.failure.message);
    }
  };

  const back = () => {
    if (screen.name === "gallery") closeBackup(screen.opened.id);
    setViewer(null);
    setScreen({ name: "home" });
  };

  const doExport = async (items: MediaItem[], label: string) => {
    if (screen.name !== "gallery") return;
    const dest = await chooseFolder(`Export ${label} to…`);
    if (!dest) return;
    setToast({ text: `Exporting 0 of ${items.length.toLocaleString()}…` });
    try {
      const result = await exportMedia(
        screen.opened.id,
        items.map((i) => i.id),
        dest,
        screen.backup.deviceName,
        (done, total) => setToast({ text: `Exporting ${done.toLocaleString()} of ${total.toLocaleString()}…` }),
      );
      const failed = result.failed.length ? ` (${result.failed.length} couldn't be copied)` : "";
      setToast({ text: `Exported ${result.exported.toLocaleString()} files${failed}.`, folder: result.folder });
    } catch (e) {
      setToast({ text: `Export failed: ${String(e)}` });
    }
  };

  return (
    <div className="app">
      {screen.name !== "gallery" ? (
        <header className="titlebar" data-tauri-drag-region>
          <span data-tauri-drag-region>BackPeek</span>
        </header>
      ) : null}

      <main className={screen.name === "gallery" ? "content-full" : "content"}>
        {error ? <p className="error center">{error}</p> : null}

        {screen.name === "home" ? (
          scan ? (
            <BackupList
              result={scan}
              scanning={scanning}
              onRescan={rescan}
              onChooseFolder={chooseBackupFolder}
              onOpen={(b) => open(b)}
            />
          ) : (
            <p className="muted center"><span className="spinner" aria-hidden /> Looking for backups…</p>
          )
        ) : null}

        {screen.name === "unlock" ? (
          <UnlockScreen
            backup={screen.backup}
            busy={screen.busy}
            error={screen.error}
            onUnlock={(pw) => open(screen.backup, pw)}
            onCancel={() => setScreen({ name: "home" })}
          />
        ) : null}

        {screen.name === "opening" ? (
          <p className="muted center"><span className="spinner" aria-hidden /> Reading {screen.backup.deviceName}…</p>
        ) : null}

        {screen.name === "gallery" ? (
          <Library
            key={screen.opened.id}
            backupId={screen.opened.id}
            deviceName={screen.backup.deviceName}
            items={screen.opened.items}
            albums={screen.opened.albums}
            onBack={back}
            onOpenItem={(items, index) => setViewer({ items, index })}
            onExport={doExport}
          />
        ) : null}
      </main>

      {viewer && screen.name === "gallery" ? (
        <Viewer
          backupId={screen.opened.id}
          items={viewer.items}
          index={viewer.index}
          onIndex={(index) => setViewer({ ...viewer, index })}
          onClose={() => setViewer(null)}
          onSave={(item) => doExport([item], item.name)}
        />
      ) : null}

      {toast ? (
        <div className="toast">
          <span>{toast.text}</span>
          {toast.folder ? (
            <button className="btn" onClick={() => revealInFinder(toast.folder!)}>Show in Finder</button>
          ) : null}
          <button className="link" onClick={() => setToast(null)} aria-label="Dismiss">✕</button>
        </div>
      ) : null}
    </div>
  );
}
