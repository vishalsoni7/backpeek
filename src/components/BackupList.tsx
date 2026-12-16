import { useEffect, useState } from "react";
import { clearThumbCache, openFullDiskAccessSettings, thumbCacheSize } from "../lib/api";
import { formatDate, formatSize, modelName } from "../lib/format";
import type { BackupInfo, ScanResult } from "../lib/types";
import { Message } from "./Message";

interface Props {
  result: ScanResult;
  onRetry: () => void;
  onOpen: (backup: BackupInfo) => void;
}

export function BackupList({ result, onRetry, onOpen }: Props) {
  switch (result.kind) {
    case "permissionDenied":
      return (
        <Message title="BackPeek needs permission to read your backups">
          <p>macOS protects the folder where iPhone backups are stored. To let BackPeek read it:</p>
          <ol>
            <li>Open <b>System Settings → Privacy &amp; Security → Full Disk Access</b>.</li>
            <li>Turn on <b>BackPeek</b> (click <b>+</b> and add it from Applications if it isn't listed).</li>
            <li>Quit and reopen BackPeek.</li>
          </ol>
          <p className="muted small">BackPeek only reads your backups. It never changes them or sends anything anywhere.</p>
          <div className="row">
            <button className="btn primary" onClick={openFullDiskAccessSettings}>Open Full Disk Access settings</button>
            <button className="btn" onClick={onRetry}>Try again</button>
          </div>
        </Message>
      );
    case "notFound":
      return (
        <Message title="No backups on this Mac yet">
          <p>
            Connect your iPhone, open it in <b>Finder</b>, choose <b>“Back up all of the data on your iPhone to this Mac”</b>, and click <b>Back Up Now</b>.
          </p>
          <p className="muted small">Looked in: <code>{result.dir}</code></p>
        </Message>
      );
    case "error":
      return (
        <Message title="Something went wrong">
          <p><code>{result.message}</code></p>
          <button className="btn" onClick={onRetry}>Try again</button>
        </Message>
      );
    case "ok":
      if (result.backups.length === 0) {
        return (
          <Message title="No backups found">
            <p className="muted small">Looked in: <code>{result.dir}</code></p>
          </Message>
        );
      }
      return (
        <section className="page">
          <h2 className="section-title">Your backups</h2>
          <div className="cards">
            {result.backups.map((b) => (
              <button key={b.id} className="card" title={b.path} onClick={() => onOpen(b)}>
                <div className="card-icon" aria-hidden>📱</div>
                <div className="card-body">
                  <div className="card-head">
                    <span className="card-title">{b.deviceName}</span>
                    {b.encrypted ? <span className="badge">🔒 Encrypted</span> : null}
                  </div>
                  <div className="muted small">
                    {modelName(b.model)}
                    {b.iosVersion ? ` · iOS ${b.iosVersion}` : ""}
                  </div>
                  <div className="muted small">Backed up {formatDate(b.lastBackup)}</div>
                </div>
              </button>
            ))}
          </div>
          <CacheNote />
        </section>
      );
  }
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
      Saved thumbnails: {formatSize(size)}. They make reopening fast and are encrypted for encrypted backups.{" "}
      <button className="link" onClick={() => clearThumbCache().then(() => setSize(0))}>Delete</button>
    </p>
  );
}
