import { Camera, ChevronLeft, ChevronRight, CircleDot, Heart, Info, MapPin, Share, X } from "lucide-react";
import { useEffect, useState } from "react";
import { itemDetails, openInMaps, rawUrl, viewUrl } from "../lib/api";
import { dayLabel, formatDuration, formatSize, timeLabel } from "../lib/format";
import type { Details, MediaItem } from "../lib/types";

interface Props {
  backupId: string;
  items: MediaItem[];
  index: number;
  onIndex: (i: number) => void;
  onClose: () => void;
  onSave: (item: MediaItem) => void;
}

export function Viewer({ backupId, items, index, onIndex, onClose, onSave }: Props) {
  const item = items[index];
  const [showInfo, setShowInfo] = useState(false);
  const [playingLive, setPlayingLive] = useState(false);

  const prev = () => onIndex((index - 1 + items.length) % items.length);
  const next = () => onIndex((index + 1) % items.length);

  useEffect(() => setPlayingLive(false), [item?.id]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
      else if (e.key === "ArrowLeft") prev();
      else if (e.key === "ArrowRight") next();
      else if (e.key === "i" && !e.metaKey) setShowInfo((s) => !s);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!item) return null;

  return (
    <div className="viewer" role="dialog" aria-label={item.name}>
      <header className="viewer-bar" data-tauri-drag-region>
        <button className="icon-btn" onClick={onClose} aria-label="Back to grid" title="Back (Esc)">
          <ChevronLeft size={20} />
        </button>
        <div className="viewer-title" data-tauri-drag-region>
          <b>{dayLabel(item.ts)}</b>
          <span>{timeLabel(item.ts)}</span>
        </div>
        <span className="spacer" data-tauri-drag-region />
        {item.liveVideo ? (
          <button
            className={`live-btn${playingLive ? " on" : ""}`}
            onClick={() => setPlayingLive((p) => !p)}
            title="Play the Live Photo"
          >
            <CircleDot size={14} /> LIVE
          </button>
        ) : null}
        {item.favorite ? <Heart size={18} className="viewer-fav" fill="currentColor" aria-label="Favorite" /> : null}
        <button className={`icon-btn${showInfo ? " on" : ""}`} onClick={() => setShowInfo((s) => !s)} aria-label="Info" title="Info (I)">
          <Info size={18} />
        </button>
        <button className="icon-btn" onClick={() => onSave(item)} aria-label="Save to a folder" title="Save to a folder">
          <Share size={18} />
        </button>
      </header>

      <div className="viewer-body">
        <div className="viewer-stage" onClick={(e) => e.target === e.currentTarget && onClose()}>
          {item.kind === "video" ? (
            <video key={item.id} src={rawUrl(backupId, item.id)} controls autoPlay playsInline />
          ) : playingLive && item.liveVideo ? (
            <video
              key={item.liveVideo}
              src={rawUrl(backupId, item.liveVideo)}
              autoPlay
              playsInline
              onEnded={() => setPlayingLive(false)}
            />
          ) : (
            <img key={item.id} src={viewUrl(backupId, item.id)} alt={item.name} draggable={false} />
          )}
          {items.length > 1 ? (
            <>
              <button className="nav prev" aria-label="Previous" onClick={prev}><ChevronLeft size={26} /></button>
              <button className="nav next" aria-label="Next" onClick={next}><ChevronRight size={26} /></button>
            </>
          ) : null}
        </div>
        {showInfo ? <InfoPanel backupId={backupId} item={item} onClose={() => setShowInfo(false)} /> : null}
      </div>
    </div>
  );
}

const TYPE_LABELS: Record<string, string> = {
  live: "Live Photo", selfie: "Selfie", portrait: "Portrait", panorama: "Panorama",
  screenshot: "Screenshot", slomo: "Slo-mo", timelapse: "Time-lapse", burst: "Burst",
};

function InfoPanel({ backupId, item, onClose }: { backupId: string; item: MediaItem; onClose: () => void }) {
  const [details, setDetails] = useState<Details | null>(null);

  useEffect(() => {
    let alive = true;
    setDetails(null);
    itemDetails(backupId, item.id).then((d) => alive && setDetails(d));
    return () => {
      alive = false;
    };
  }, [backupId, item.id]);

  const w = details?.width ?? item.width;
  const h = details?.height ?? item.height;
  const megapixels = w && h && item.kind === "photo" ? `${((w * h) / 1e6).toFixed(0)} MP` : "";
  const camera = [details?.cameraMake, details?.cameraModel]
    .filter(Boolean)
    .join(" ")
    .replace(/^Apple (iPhone)/, "$1");
  const exposure = [
    details?.iso ? `ISO ${Math.round(details.iso)}` : "",
    details?.focalLength ? `${Number(details.focalLength.toFixed(2))} mm` : "",
    details?.aperture ? `ƒ${details.aperture.toFixed(1)}` : "",
    details?.shutterSpeed
      ? details.shutterSpeed >= 1
        ? `${details.shutterSpeed.toFixed(1)} s`
        : `1/${Math.round(1 / details.shutterSpeed)} s`
      : "",
  ].filter(Boolean);
  const hasLocation = details?.latitude != null && details?.longitude != null;

  return (
    <aside className="info-panel">
      <div className="info-head">
        <b>Info</b>
        <button className="icon-btn" onClick={onClose} aria-label="Close info"><X size={16} /></button>
      </div>

      <div className="info-block">
        <div className="info-title">{item.name}</div>
        <div>{dayLabel(item.ts)} {timeLabel(item.ts)}</div>
        <div className="muted">
          {[w && h ? `${w} × ${h}` : "", megapixels, formatSize(item.size), item.kind === "video" ? formatDuration(item.duration) : ""]
            .filter(Boolean)
            .join(" · ")}
        </div>
        {item.types.length || item.favorite ? (
          <div className="chips">
            {item.favorite ? <span className="chip">♥ Favorite</span> : null}
            {item.types.map((t) => <span key={t} className="chip">{TYPE_LABELS[t] ?? t}</span>)}
          </div>
        ) : null}
      </div>

      {camera || details?.lens || exposure.length ? (
        <div className="info-block">
          <div className="info-row"><Camera size={15} /> <b>{camera || "Camera"}</b></div>
          {details?.lens ? <div className="muted small">{details.lens}</div> : null}
          {exposure.length ? (
            <div className="exif">
              {exposure.map((e) => <span key={e}>{e}</span>)}
            </div>
          ) : null}
        </div>
      ) : null}

      {hasLocation ? (
        <div className="info-block">
          <div className="info-row"><MapPin size={15} /> <b>Location</b></div>
          <div className="muted small">{details!.latitude!.toFixed(5)}, {details!.longitude!.toFixed(5)}</div>
          <button className="btn small-btn" onClick={() => openInMaps(details!.latitude!, details!.longitude!)}>
            Open in Maps
          </button>
        </div>
      ) : null}

      <div className="info-block muted small">
        <div>From: {item.source}</div>
        <div className="path" title={item.path}>{item.path}</div>
      </div>
    </aside>
  );
}
