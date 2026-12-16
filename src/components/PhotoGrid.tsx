import { useVirtualizer } from "@tanstack/react-virtual";
import { CircleDot, Heart } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { thumbUrl } from "../lib/api";
import { formatDuration, monthLabel } from "../lib/format";
import type { MediaItem } from "../lib/types";

type Row =
  | { type: "header"; key: string; label: string }
  | { type: "tiles"; key: string; items: MediaItem[]; start: number };

const GAP = 2;
const HEADER_HEIGHT = 58;
const PADDING_X = 20;

interface Props {
  backupId: string;
  items: MediaItem[];
  tileSize: number;
  /** Scroll to the header with this label; `nonce` makes repeated jumps work. */
  jumpTo: { label: string; nonce: number } | null;
  onOpen: (index: number) => void;
}

export function PhotoGrid({ backupId, items, tileSize, jumpTo, onOpen }: Props) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);

  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const measure = () => setWidth(el.clientWidth - PADDING_X * 2);
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    measure();
    return () => ro.disconnect();
  }, []);

  const columns = Math.max(1, Math.floor((width + GAP) / (tileSize + GAP)));
  const tile = width > 0 ? (width - GAP * (columns - 1)) / columns : tileSize;

  const rows = useMemo<Row[]>(() => {
    const out: Row[] = [];
    let i = 0;
    while (i < items.length) {
      const label = monthLabel(items[i].ts);
      let j = i;
      while (j < items.length && monthLabel(items[j].ts) === label) j++;
      out.push({ type: "header", key: `h-${i}`, label });
      for (let k = i; k < j; k += columns) {
        out.push({ type: "tiles", key: `r-${k}`, items: items.slice(k, Math.min(k + columns, j)), start: k });
      }
      i = j;
    }
    return out;
  }, [items, columns]);

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (i) => (rows[i]?.type === "header" ? HEADER_HEIGHT : tile + GAP),
    overscan: 6,
  });

  useEffect(() => {
    virtualizer.measure();
  }, [rows, tile, virtualizer]);

  useEffect(() => {
    if (!jumpTo) return;
    const index = rows.findIndex((r) => r.type === "header" && r.label === jumpTo.label);
    if (index >= 0) virtualizer.scrollToIndex(index, { align: "start" });
    // Only when a new jump is requested.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [jumpTo?.nonce]);

  return (
    <div className="grid-scroll" ref={scrollRef}>
      <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
        {virtualizer.getVirtualItems().map((v) => {
          const row = rows[v.index];
          return (
            <div
              key={row.key}
              className={row.type === "header" ? "grid-header" : "tile-row"}
              style={{ position: "absolute", top: 0, left: 0, right: 0, transform: `translateY(${v.start}px)`, height: v.size }}
            >
              {row.type === "header" ? (
                row.label
              ) : (
                row.items.map((item, n) => (
                  <Tile key={item.id} backupId={backupId} item={item} size={tile} onClick={() => onOpen(row.start + n)} />
                ))
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

export function Thumb({ backupId, item }: { backupId: string; item: MediaItem }) {
  const [state, setState] = useState<"loading" | "ok" | "failed">("loading");
  const [src, setSrc] = useState<string | null>(null);

  // Ask for the thumbnail only if the tile is still on screen a moment later, so tiles
  // that fly past while scrolling fast don't queue up work.
  useEffect(() => {
    const t = setTimeout(() => setSrc(thumbUrl(backupId, item.id)), 90);
    return () => clearTimeout(t);
  }, [backupId, item.id]);

  return (
    <>
      {state !== "failed" && src ? (
        <img
          src={src}
          alt=""
          draggable={false}
          loading="lazy"
          className={state === "ok" ? "ok" : ""}
          onLoad={(e) => setState(e.currentTarget.naturalWidth > 1 ? "ok" : "failed")}
          onError={() => setState("failed")}
        />
      ) : null}
      {state !== "ok" ? (
        <span className="tile-placeholder">
          <span aria-hidden>{item.kind === "video" ? "🎬" : "🖼️"}</span>
          {state === "failed" ? <span className="tile-name">{item.name}</span> : null}
        </span>
      ) : null}
    </>
  );
}

function Tile({ backupId, item, size, onClick }: { backupId: string; item: MediaItem; size: number; onClick: () => void }) {
  return (
    <button className="tile" style={{ width: size, height: size }} onClick={onClick} title={item.name}>
      <Thumb backupId={backupId} item={item} />
      {item.favorite ? <Heart size={13} className="tile-fav" fill="currentColor" /> : null}
      {item.liveVideo ? <CircleDot size={14} className="tile-live" /> : null}
      {item.kind === "video" ? <span className="tile-duration">{formatDuration(item.duration) || "▶"}</span> : null}
    </button>
  );
}
