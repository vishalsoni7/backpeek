import { Camera, ChevronLeft, ChevronRight, CircleDot, FolderDown, Heart, Info, MapPin, Share, X } from "lucide-react";
import { anchorOf, type Anchor } from "../lib/api";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { itemDetails, openInMaps, rawUrl, thumbUrl, viewUrl } from "../lib/api";
import { dayLabel, formatDuration, formatSize, timeLabel } from "../lib/format";
import type { Details, MediaItem } from "../lib/types";
import { Thumb } from "./PhotoGrid";

/** Photos kept on each side of the current one, so a swipe always has something to show. */
const NEIGHBOURS = 3;
/** A scroll has settled when no scroll events arrive for this long (ms). */
const SETTLE_MS = 120;

interface Props {
  backupId: string;
  items: MediaItem[];
  index: number;
  onIndex: (i: number) => void;
  onClose: () => void;
  onSave: (item: MediaItem) => void;
  onShare: (item: MediaItem, anchor: Anchor) => void;
}

export function Viewer({ backupId, items, index, onIndex, onClose, onSave, onShare }: Props) {
  const item = items[index];
  const [showInfo, setShowInfo] = useState(false);
  const [playingLive, setPlayingLive] = useState(false);

  useEffect(() => setPlayingLive(false), [item?.id]);

  // Swiping works like Photos: the photos sit side by side in a strip that macOS scrolls
  // itself, so the photo follows the fingers exactly, with the system's own momentum, and
  // snaps to the next one. Only the photos near the current one are in the strip.
  const stripRef = useRef<HTMLDivElement>(null);
  const start = Math.max(0, index - NEIGHBOURS);
  const end = Math.min(items.length - 1, index + NEIGHBOURS);
  const slides = items.slice(start, end + 1);
  const onIndexRef = useRef(onIndex);
  onIndexRef.current = onIndex;
  const pos = useRef({ index, start });
  pos.current = { index, start };
  /** Where an arrow or filmstrip click is scrolling to, before the scroll finishes. */
  const target = useRef<number | null>(null);

  // Line the strip up with the current photo when it changes or the window resizes.
  // The photos keep their keys, so when the strip shifts this jump can't be seen.
  const align = () => {
    const el = stripRef.current;
    if (!el) return;
    const want = (pos.current.index - pos.current.start) * el.clientWidth;
    if (Math.abs(el.scrollLeft - want) > 1) el.scrollLeft = want;
  };
  useLayoutEffect(align, [index, start]);
  useEffect(() => {
    const el = stripRef.current;
    if (!el) return;
    const ro = new ResizeObserver(align);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // When the scrolling stops, the photo in view becomes the current one.
  useEffect(() => {
    const el = stripRef.current;
    if (!el) return;
    let timer: number | undefined;
    const settle = () => {
      window.clearTimeout(timer);
      const to = pos.current.start + Math.round(el.scrollLeft / el.clientWidth);
      // An arrow press interrupted an earlier slide: wait until we reach the new target.
      if (target.current !== null && to !== target.current) return;
      target.current = null;
      if (to !== pos.current.index) onIndexRef.current(Math.max(0, Math.min(items.length - 1, to)));
    };
    const onScroll = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(settle, SETTLE_MS);
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    el.addEventListener("scrollend", settle);
    return () => {
      window.clearTimeout(timer);
      el.removeEventListener("scroll", onScroll);
      el.removeEventListener("scrollend", settle);
    };
  }, [items.length]);

  // Arrows, keys and the filmstrip slide the strip too; far jumps go straight there.
  const go = (to: number) => {
    if (to < 0 || to >= items.length) return;
    const el = stripRef.current;
    if (el && Math.abs(to - index) <= NEIGHBOURS) {
      target.current = to;
      el.scrollTo({ left: (to - start) * el.clientWidth, behavior: "smooth" });
    } else {
      target.current = null;
      onIndex(to);
    }
  };
  const prev = () => go((target.current ?? index) - 1);
  const next = () => go((target.current ?? index) + 1);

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
          <FolderDown size={18} />
        </button>
        <button className="icon-btn" onClick={(e) => onShare(item, anchorOf(e.currentTarget))} aria-label="Share" title="Share">
          <Share size={18} />
        </button>
      </header>

      <div className="viewer-body">
        <div className="viewer-main">
        <div className="viewer-stage" onClick={(e) => e.target === e.currentTarget && onClose()}>
          <div className="viewer-strip" ref={stripRef}>
            {slides.map((it, n) => {
              const i = start + n;
              const current = i === index;
              return (
                <div key={it.id} className="viewer-media" onClick={(e) => e.target === e.currentTarget && onClose()}>
                  {current && it.kind === "video" ? (
                    <video src={rawUrl(backupId, it.id)} controls autoPlay playsInline />
                  ) : current && playingLive && it.liveVideo ? (
                    <video src={rawUrl(backupId, it.liveVideo)} autoPlay playsInline onEnded={() => setPlayingLive(false)} />
                  ) : it.kind === "photo" && Math.abs(i - index) <= 1 ? (
                    // The current photo and its neighbours at full size, so swiping shows them sharp.
                    <img src={viewUrl(backupId, it.id)} alt={it.name} draggable={false} />
                  ) : (
                    <img src={thumbUrl(backupId, it.id)} alt={it.name} draggable={false} className="slide-thumb" />
                  )}
                </div>
              );
            })}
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
