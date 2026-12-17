import { ChevronRight, CloudOff, FolderOpen, CodeXml, Lock, RefreshCw, ShieldCheck, Smartphone } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { backupSize, clearThumbCache, openFullDiskAccessSettings, thumbCacheSize } from "../lib/api";
import { formatDate, formatSize, modelName, relativeTime } from "../lib/format";
import type { BackupInfo, ScanResult } from "../lib/types";

interface Props {
  result: ScanResult;
  scanning: boolean;
  onRescan: () => void;
  onChooseFolder: () => void;
  onOpen: (backup: BackupInfo) => void;
}

export function BackupList({ result, scanning, onRescan, onChooseFolder, onOpen }: Props) {
  const actions = (
    <div className="home-actions">
      <button className="btn" onClick={onChooseFolder} title="Open backups from another folder or an external drive">
        <FolderOpen size={15} /> Other folder…
      </button>
      <button className="btn" onClick={onRescan} disabled={scanning}>
        <RefreshCw size={15} className={scanning ? "spin" : ""} /> {scanning ? "Scanning" : "Rescan"}
      </button>
    </div>
  );

  return (
    <div className="home">
      <section className="home-hero">
        <img className="home-icon" src="/logo.png" alt="" width="88" height="88" />
        <div>
          <h1>Peek inside your iPhone backups</h1>
          <p className="muted">Pick a backup to browse its photos and videos, even if it's encrypted.</p>
        </div>
      </section>

      <div className="home-head">
        <h2>{result.kind === "ok" && result.backups.length ? "Backups on this Mac" : "Backups"}</h2>
        {actions}
      </div>

      <Body result={result} onRescan={onRescan} onChooseFolder={onChooseFolder} onOpen={onOpen} />

      <footer className="trust">
        <Trust icon={<CloudOff size={18} />} title="Offline">Nothing is uploaded. No account, no tracking.</Trust>
        <Trust icon={<ShieldCheck size={18} />} title="Read-only">Your backups are never changed.</Trust>
        <Trust icon={<Lock size={18} />} title="Private">Your backup password is never saved.</Trust>
        <Trust icon={<CodeXml size={18} />} title="Open source">Free, and anyone can check the code.</Trust>
      </footer>
      <CacheNote />
    </div>
  );
}

function Body({ result, onRescan, onChooseFolder, onOpen }: Omit<Props, "scanning">) {
  switch (result.kind) {
    case "permissionDenied":
      return (
        <Notice title="Allow BackPeek to read your backups">
          <p>macOS protects the folder where iPhone backups are kept. To give BackPeek access:</p>
          <ol>
            <li>Open <b>System Settings → Privacy &amp; Security → Full Disk Access</b>.</li>
            <li>Turn on <b>BackPeek</b>. If it isn't listed, click <b>+</b> and add it from Applications.</li>
            <li>Quit and reopen BackPeek.</li>
          </ol>
          <div className="row">
            <button className="btn primary" onClick={openFullDiskAccessSettings}>Open Full Disk Access settings</button>
            <button className="btn" onClick={onRescan}>Try again</button>
          </div>
        </Notice>
      );
    case "notFound":
    case "ok":
      if (result.kind === "ok" && result.backups.length) {
        return (
          <div className="backups">
            {result.backups.map((b) => <BackupCard key={b.id} backup={b} onOpen={() => onOpen(b)} />)}
          </div>
        );
      }
      return (
        <Notice title="No backups found on this Mac">
          <ol>
            <li>Connect your iPhone and open it in the <b>Finder</b> sidebar.</li>
            <li>Choose <b>“Back up all of the data on your iPhone to this Mac”</b>.</li>
            <li>Click <b>Back Up Now</b>, then come back and click <b>Rescan</b>.</li>
          </ol>
          <p className="muted small">
            Backups on an external drive? <button className="link" onClick={onChooseFolder}>Choose their folder</button>.
          </p>
          <p className="muted small">Looked in: <code>{result.dir}</code></p>
        </Notice>
      );
    case "error":
      return (
        <Notice title="Something went wrong">
          <p><code>{result.message}</code></p>
          <button className="btn" onClick={onRescan}>Try again</button>
        </Notice>
      );
  }
}

function BackupCard({ backup, onOpen }: { backup: BackupInfo; onOpen: () => void }) {
  const [size, setSize] = useState<number | null>(null);
  useEffect(() => {
    backupSize(backup.path).then(setSize).catch(() => setSize(null));
  }, [backup.path]);

  return (
    <button className="backup" onClick={onOpen} title={backup.path}>
      <span className="device" aria-hidden>
        <Smartphone size={30} strokeWidth={1.5} />
      </span>
      <span className="backup-body">
        <span className="backup-name">{backup.deviceName}</span>
        <span className="muted">
          {modelName(backup.model)}
          {backup.iosVersion ? ` · iOS ${backup.iosVersion}` : ""}
        </span>
        <span className="backup-meta">
          <span title={formatDate(backup.lastBackup)}>Backed up {relativeTime(backup.lastBackup)}</span>
          {size ? <span>{formatSize(size)}</span> : null}
          {backup.encrypted ? (
            <span className="tag"><Lock size={11} /> Encrypted</span>
          ) : null}
        </span>
      </span>
      <ChevronRight size={18} className="backup-go" />
    </button>
  );
}

function Notice({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="notice">
      <h3>{title}</h3>
      {children}
    </div>
  );
}

function Trust({ icon, title, children }: { icon: ReactNode; title: string; children: ReactNode }) {
  return (
    <div className="trust-item">
      <span className="trust-icon">{icon}</span>
      <span>
        <b>{title}</b>
        <span className="muted small">{children}</span>
      </span>
    </div>
  );
}

/** Saved thumbnails: how much space they use, and a button to delete them. */
function CacheNote() {
  const [size, setSize] = useState<number | null>(null);
  useEffect(() => {
    thumbCacheSize().then(setSize).catch(() => setSize(null));
  }, []);
  if (!size) return null;
  return (
    <p className="muted small cache-note">
      Saved thumbnails use {formatSize(size)} (encrypted for encrypted backups).{" "}
      <button className="link" onClick={() => clearThumbCache().then(() => setSize(0))}>Delete them</button>
    </p>
  );
}
