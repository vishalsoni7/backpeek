import { ChevronLeft, Lock } from "lucide-react";
import { useState, type FormEvent } from "react";
import type { BackupInfo } from "../lib/types";

interface Props {
  backup: BackupInfo;
  busy: boolean;
  error: string | null;
  onUnlock: (password: string) => void;
  onCancel: () => void;
}

export function UnlockScreen({ backup, busy, error, onUnlock, onCancel }: Props) {
  const [password, setPassword] = useState("");

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (password && !busy) onUnlock(password);
  };

  return (
    <div className="unlock">
      <button className="link unlock-back" onClick={onCancel} disabled={busy}>
        <ChevronLeft size={15} /> Backups
      </button>
      <div className="unlock-badge" aria-hidden>
        <img src="/logo.png" alt="" width="76" height="76" />
        <span><Lock size={16} strokeWidth={2.4} /></span>
      </div>
      <h2>Unlock “{backup.deviceName}”</h2>
      <p>
        Enter the <b>backup password</b> you chose when you turned on “Encrypt local backup” in Finder or iTunes.
        It isn't your iPhone passcode or Apple ID password.
      </p>
      <form onSubmit={submit} className="unlock-form">
        <input
          type="password"
          autoFocus
          placeholder="Backup password"
          value={password}
          disabled={busy}
          onChange={(e) => setPassword(e.target.value)}
          autoComplete="off"
          spellCheck={false}
        />
        <button className="btn primary" type="submit" disabled={!password || busy}>
          {busy ? "Unlocking…" : "Unlock"}
        </button>
      </form>
      {busy ? (
        <p className="muted small">
          <span className="spinner" aria-hidden /> Unlocking takes a few seconds. Apple makes this step slow on purpose to protect your backup.
        </p>
      ) : null}
      {error ? <p className="error">{error}</p> : null}
      <p className="muted small unlock-note">
        Your password never leaves this Mac and isn't saved. Nothing in the backup is changed.
      </p>
    </div>
  );
}
