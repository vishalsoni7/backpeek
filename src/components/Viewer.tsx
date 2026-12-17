import { Camera, ChevronLeft, ChevronRight, CircleDot, Heart, Info, MapPin, Share, X } from "lucide-react";
import { useEffect, useRef, useState, type WheelEvent } from "react";
import { itemDetails, openInMaps, rawUrl, viewUrl } from "../lib/api";
import { dayLabel, formatDuration, formatSize, timeLabel } from "../lib/format";
import type { Details, MediaItem } from "../lib/types";
import { Thumb } from "./PhotoGrid";

/** How far (in trackpad scroll units) a two-finger swipe must travel to change photo. */
const SWIPE_THRESHOLD = 90;
/** A swipe has ended when no scroll events arrive for this long (ms), including momentum. */
const SWIPE_END_MS = 160;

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

  // Like Photos: stop at the first and last item instead of wrapping around.
  const [direction, setDirection] = useState<"next" | "prev" | null>(null);
  const go = (to: number) => {
    if (to < 0 || to >= items.length || to === index) return;
    setDirection(to > index ? "next" : "prev");
    onIndex(to);
  };
  const prev = () => go(index - 1);
  const next = () => go(index + 1);

  useEffect(() => setPlayingLive(false), [item?.id]);

  // Two-finger horizontal swipe on the trackpad: the photo follows the fingers, and past a
  // threshold moves to the next/previous one. The rest of that gesture (including macOS's
  // momentum scrolling) is then ignored, so one swipe moves exactly one photo.
  const [dragX, setDragX] = useState(0);
  const swipe = useRef({ total: 0, done: false, timer: 0 as number | undefined });
  const onWheel = (e: WheelEvent) => {
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return; // vertical scroll: not a swipe
    const g = swipe.current;
    window.clearTimeout(g.timer);
    g.timer = window.setTimeout(() => {
      g.total = 0;
      g.done = false;
      setDragX(0);
    }, SWIPE_END_MS);
    if (g.done) return;
    g.total += e.deltaX;
    const atStart = index === 0 && g.total < 0;
    const atEnd = index === items.length - 1 && g.total > 0;
    if (!atStart && !atEnd && Math.abs(g.total) >= SWIPE_THRESHOLD) {
      g.done = true;
      setDragX(0);
      if (g.total > 0) next();
      else prev();
      return;
    }
    // Follow the fingers; resist at the ends (rubber band).
    setDragX(-g.total * (atStart || atEnd ? 0.25 : 0.9));
  };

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
        <div className="viewer-main" onWheel={onWheel}>
        <div className="viewer-stage" onClick={(e) => e.target === e.currentTarget && onClose()}>
          <div
            key={item.id}
            className={`viewer-media${dragX ? " dragging" : ""}${direction ? ` from-${direction}` : ""}`}
            style={dragX ? { transform: `translateX(${dragX}px)` } : undefined}
            onClick={(e) => e.target === e.currentTarget && onClose()}
          >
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
          </div>
          {index > 0 ? (
            <button className="nav prev" aria-label="Previous" onClick={prev}><ChevronLeft size={26} /></button>
          ) : null}
          {index < items.length - 1 ? (
            <button className="nav next" aria-label="Next" onClick={next}><ChevronRight size={26} /></button>
          ) : null}
        </div>
        {items.length > 1 ? <Filmstrip backupId={backupId} items={items} index={index} onPick={go} /> : null}
        </div>
        {showInfo ? <InfoPanel backupId={backupId} item={item} onClose={() => setShowInfo(false)} /> : null}
      </div>
    </div>
  );
}

/**
 * The strip of thumbnails under the photo, like on the iPhone: the current item is wider
 * and centred; click any thumbnail to jump to it. Only the thumbnails near the current item
 * are drawn, so it stays fast with tens of thousands of items.
 */
function Filmstrip({ backupId, items, index, onPick }: {
  backupId: string;
  items: MediaItem[];
  index: number;
  onPick: (i: number) => void;
}) {
  const SMALL = 34;
  const CURRENT = 62;
  const GAP = 2;
  const REACH = 40;
  const from = Math.max(0, index - REACH);
  const to = Math.min(items.length, index + REACH + 1);

  const offset = (i: number) => {
    if (i === index) return -CURRENT / 2;
    const steps = Math.abs(i - index) - 1;
    const away = CURRENT / 2 + GAP + steps * (SMALL + GAP);
    return i < index ? -(away + SMALL) : away;
  };

  return (
    <div className="filmstrip" aria-label="All items">
      <div className="film-track">
        {items.slice(from, to).map((it, k) => {
          const i = from + k;
          const current = i === index;
          return (
            <button
              key={it.id}
              className={`film${current ? " on" : ""}`}
              style={{ width: current ? CURRENT : SMALL, transform: `translateX(${offset(i)}px)` }}
              onClick={() => onPick(i)}
              aria-label={it.name}
              aria-current={current}
            >
              <Thumb backupId={backupId} item={it} />
            </button>
          );
        })}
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
