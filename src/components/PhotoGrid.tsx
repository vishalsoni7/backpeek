import { useVirtualizer } from "@tanstack/react-virtual";
import { CircleCheck, CircleDot, Heart } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent, type PointerEvent } from "react";
import { thumbUrl } from "../lib/api";
import { formatDuration, monthLabel } from "../lib/format";
import type { MediaItem } from "../lib/types";

type Row =
  | { type: "header"; key: string; label: string }
  | { type: "tiles"; key: string; items: MediaItem[]; start: number };

const GAP = 2;
const HEADER_HEIGHT = 58;
const PADDING_X = 20;
/** How far the pointer must move with the button down before it counts as a drag. */
const DRAG_DISTANCE = 6;

export interface ClickMods {
  /** Cmd (or Ctrl): add or remove one item. */
  toggle: boolean;
  /** Shift: select everything between the last clicked item and this one. */
  range: boolean;
}

interface Props {
  backupId: string;
  items: MediaItem[];
  tileSize: number;
  /** Scroll to the header with this label; `nonce` makes repeated jumps work. */
  jumpTo: { label: string; nonce: number } | null;
  selected: Set<string>;
  /** A click on a tile: opens it, or with ⌘ or Shift selects it. */
  onSelect: (index: number, mods: ClickMods) => void;
  /** The pointer was dragged from this tile: start dragging files out of the window. */
  onDragOut: (index: number) => void;
  /** A click on the empty space between tiles. */
  onBackgroundClick: () => void;
}

export function PhotoGrid({
  backupId, items, tileSize, jumpTo, selected, onSelect, onDragOut, onBackgroundClick,
}: Props) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const press = useRef<{ x: number; y: number; index: number } | null>(null);
  /** Set when the pointer moved far enough to drag, so the click that follows is ignored. */
  const dragged = useRef(false);

  const tileIndex = (target: EventTarget) => {
    const el = (target as HTMLElement).closest<HTMLElement>("[data-index]");
    return el ? Number(el.dataset.index) : null;
  };

  // Watch for drags on the whole grid (not each tile), so a quick flick that leaves the
  // tile at once still counts.
  const onPointerDown = (e: PointerEvent) => {
    const index = tileIndex(e.target);
    press.current = e.button === 0 && index !== null ? { x: e.clientX, y: e.clientY, index } : null;
    dragged.current = false;
  };
  const onPointerMove = (e: PointerEvent) => {
    const p = press.current;
    if (!p) return;
    if (!(e.buttons & 1)) {
      press.current = null;
    } else if (Math.hypot(e.clientX - p.x, e.clientY - p.y) > DRAG_DISTANCE) {
      press.current = null;
      dragged.current = true;
      onDragOut(p.index);
    }
  };
  const onClickCapture = (e: MouseEvent) => {
    if (dragged.current) {
      // The end of a drag, not a click: don't open the item.
      dragged.current = false;
      e.stopPropagation();
    }
  };
  const onClick = (e: MouseEvent) => {
    if (tileIndex(e.target) === null) onBackgroundClick();
  };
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
    <div
      className="grid-scroll"
      ref={scrollRef}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={() => (press.current = null)}
      onClickCapture={onClickCapture}
      onClick={onClick}
    >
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
                row.items.map((item, n) => {
                  const index = row.start + n;
                  return (
                    <Tile
                      key={item.id}
                      backupId={backupId}
                      item={item}
                      index={index}
                      size={tile}
                      selected={selected.has(item.id)}
                      onClick={(e) => onSelect(index, { toggle: e.metaKey || e.ctrlKey, range: e.shiftKey })}
                    />
                  );
                })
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

interface TileProps {
  backupId: string;
  item: MediaItem;
  index: number;
  size: number;
  selected: boolean;
  onClick: (e: MouseEvent) => void;
}

function Tile({ backupId, item, index, size, selected, onClick }: TileProps) {
  return (
    <button
      className={`tile${selected ? " sel" : ""}`}
      style={{ width: size, height: size }}
      data-index={index}
      aria-pressed={selected}
      onClick={onClick}
      title={item.name}
    >
      <Thumb backupId={backupId} item={item} />
      {item.favorite ? <Heart size={13} className="tile-fav" fill="currentColor" /> : null}
      {item.liveVideo ? <CircleDot size={14} className="tile-live" /> : null}
      {item.kind === "video" ? <span className="tile-duration">{formatDuration(item.duration) || "▶"}</span> : null}
      {selected ? <CircleCheck size={20} className="tile-check" aria-hidden /> : null}
    </button>
  );
}
