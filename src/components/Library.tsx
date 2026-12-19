import { Copy, FolderDown, Minus, Plus, Share, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { anchorOf, type Anchor } from "../lib/api";
import {
  collectionTitle, countAll, defaultCollection, filterItems, type CollectionKey,
} from "../lib/collections";
import { dateRange, plural } from "../lib/format";
import type { Album, MediaItem } from "../lib/types";
import { Overview } from "./Overview";
import { PhotoGrid, type ClickMods } from "./PhotoGrid";
import { Sidebar } from "./Sidebar";

type Zoom = "years" | "months" | "all";

interface Props {
  backupId: string;
  deviceName: string;
  items: MediaItem[];
  albums: Album[];
  onBack: () => void;
  onOpenItem: (items: MediaItem[], index: number) => void;
  onExport: (items: MediaItem[], label: string) => void;
  onShare: (items: MediaItem[], anchor: Anchor) => void;
  onCopy: (items: MediaItem[]) => void;
  onDragOut: (items: MediaItem[]) => void;
  /** False while the viewer is open, so keyboard shortcuts go to the viewer. */
  keyboardActive: boolean;
}

export function Library({
  backupId, deviceName, items, albums, onBack, onOpenItem, onExport, onShare, onCopy, onDragOut, keyboardActive,
}: Props) {
  const counts = useMemo(() => countAll(items), [items]);
  const [selected, setSelected] = useState<CollectionKey>(() => defaultCollection(counts));
  const [zoom, setZoom] = useState<Zoom>("all");
  const [tileSize, setTileSize] = useState(160);
  const [jumpTo, setJumpTo] = useState<{ label: string; nonce: number } | null>(null);
  const [yearTarget, setYearTarget] = useState<string | null>(null);
  const [selection, setSelection] = useState<Set<string>>(() => new Set());
  /** Where the last plain or Cmd click was, for Shift-click ranges. */
  const lastClicked = useRef<number | null>(null);

  const shown = useMemo(() => filterItems(items, selected), [items, selected]);
  const isLibrary = selected.kind === "library";
  const effectiveZoom: Zoom = isLibrary ? zoom : "all";
  const title = collectionTitle(selected, albums);

  const clearSelection = () => {
    setSelection(new Set());
    lastClicked.current = null;
  };

  const select = (key: CollectionKey) => {
    setSelected(key);
    setZoom("all");
    setJumpTo(null);
    clearSelection();
  };

  // Selected items in the order they appear.
  const chosen = useMemo(() => shown.filter((i) => selection.has(i.id)), [shown, selection]);

  const clickTile = (index: number, mods: ClickMods) => {
    const id = shown[index].id;
    if (mods.range && lastClicked.current !== null) {
      const [a, b] = [lastClicked.current, index].sort((x, y) => x - y);
      const next = new Set(mods.toggle ? selection : []);
      for (let i = a; i <= b; i++) next.add(shown[i].id);
      setSelection(next);
      return;
    }
    lastClicked.current = index;
    if (mods.toggle) {
      const next = new Set(selection);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      setSelection(next);
    } else {
      // A plain click opens the item. ⌘-click and Shift-click select.
      onOpenItem(shown, index);
    }
  };

  const dragTile = (index: number) => {
    const item = shown[index];
    if (selection.has(item.id)) {
      onDragOut(chosen);
    } else {
      // Dragging an unselected photo drags just that one, like Photos.
      setSelection(new Set([item.id]));
      lastClicked.current = index;
      onDragOut([item]);
    }
  };

  // Keyboard: Cmd+A, Cmd+C, Esc, and Space or Return to open.
  useEffect(() => {
    if (!keyboardActive || effectiveZoom !== "all") return;
    const onKey = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).closest("input, textarea")) return;
      const cmd = e.metaKey || e.ctrlKey;
      if (cmd && e.key.toLowerCase() === "a") {
        e.preventDefault();
        setSelection(new Set(shown.map((i) => i.id)));
      } else if (cmd && e.key.toLowerCase() === "c" && chosen.length) {
        e.preventDefault();
        onCopy(chosen);
      } else if (e.key === "Escape" && selection.size) {
        clearSelection();
      } else if ((e.key === " " || e.key === "Enter") && chosen.length) {
        e.preventDefault();
        onOpenItem(shown, shown.indexOf(chosen[0]));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [keyboardActive, effectiveZoom, shown, chosen, selection, onCopy, onOpenItem]);

  // After picking a year, scroll the Months view to that year's first month.
  useEffect(() => {
    if (effectiveZoom !== "months" || !yearTarget) return;
    document.querySelector(`.period[data-year="${yearTarget}"]`)?.scrollIntoView({ block: "start" });
    setYearTarget(null);
  }, [effectiveZoom, yearTarget]);

  const photos = shown.filter((i) => i.kind === "photo").length;
  const videos = shown.length - photos;
  const subtitle = [
    photos ? plural(photos, "photo") : "",
    videos ? plural(videos, "video") : "",
  ]
    .filter(Boolean)
    .join(", ");

  return (
    <div className="library">
      <Sidebar
        deviceName={deviceName}
        counts={counts}
        albums={albums}
        selected={selected}
        onSelect={select}
        onBack={onBack}
      />
      <section className="main">
        <header className="toolbar" data-tauri-drag-region>
          <div className="zoom" title="Thumbnail size">
            <button className="icon-btn" onClick={() => setTileSize((s) => Math.max(80, s - 30))} aria-label="Smaller">
              <Minus size={14} />
            </button>
            <input
              type="range" min={80} max={340} value={tileSize} aria-label="Thumbnail size"
              disabled={effectiveZoom !== "all"}
              onChange={(e) => setTileSize(Number(e.target.value))}
            />
            <button className="icon-btn" onClick={() => setTileSize((s) => Math.min(340, s + 30))} aria-label="Bigger">
              <Plus size={14} />
            </button>
          </div>
          <span className="spacer" data-tauri-drag-region />
          {isLibrary ? (
            <div className="seg" role="tablist" aria-label="View">
              {(["years", "months", "all"] as Zoom[]).map((z) => (
                <button key={z} role="tab" aria-selected={zoom === z} className={zoom === z ? "on" : ""} onClick={() => { setZoom(z); clearSelection(); }}>
                  {z === "years" ? "Years" : z === "months" ? "Months" : "All Photos"}
                </button>
              ))}
            </div>
          ) : null}
          <span className="spacer" data-tauri-drag-region />
          {chosen.length ? (
            <div className="sel-actions">
              <span className="sel-count">{chosen.length.toLocaleString()} selected</span>
              <button className="btn toolbar-btn" onClick={(e) => onShare(chosen, anchorOf(e.currentTarget))} title="AirDrop, Messages, Mail and more">
                <Share size={15} /> <span className="btn-label">Share</span>
              </button>
              <button className="btn toolbar-btn" onClick={() => onCopy(chosen)} title="Copy as files, to paste in Finder or another app (⌘C)">
                <Copy size={15} /> <span className="btn-label">Copy</span>
              </button>
              <button className="btn toolbar-btn" onClick={() => onExport(chosen, plural(chosen.length, "item"))} title="Save the selected items to a folder">
                <FolderDown size={15} /> <span className="btn-label">Export</span>
              </button>
              <button className="icon-btn" onClick={clearSelection} aria-label="Deselect all" title="Deselect (Esc)">
                <X size={15} />
              </button>
            </div>
          ) : (
            <button
              className="btn toolbar-btn"
              disabled={!shown.length}
              onClick={() => onExport(shown, title)}
              title={`Save all ${shown.length.toLocaleString()} items in ${title} to a folder`}
            >
              <FolderDown size={15} /> Export All
            </button>
          )}
        </header>

        <div className="collection-head">
          <h1>{title}</h1>
          <span className="muted">{[subtitle, dateRange(shown)].filter(Boolean).join(" · ")}</span>
        </div>

        {shown.length === 0 ? (
          <EmptyState selected={selected} />
        ) : effectiveZoom === "all" ? (
          <PhotoGrid
            key={JSON.stringify(selected)}
            backupId={backupId}
            items={shown}
            tileSize={tileSize}
            jumpTo={jumpTo}
            selected={selection}
            onSelect={clickTile}
            onDragOut={dragTile}
            onBackgroundClick={clearSelection}
          />
        ) : (
          <Overview
            backupId={backupId}
            items={shown}
            by={effectiveZoom}
            onPick={(label) => {
              if (effectiveZoom === "years") {
                setYearTarget(label);
                setZoom("months");
              } else {
                setZoom("all");
                setJumpTo({ label, nonce: Date.now() });
              }
            }}
          />
        )}
      </section>
    </div>
  );
}

function EmptyState({ selected }: { selected: CollectionKey }) {
  return (
    <div className="message">
      <h2>Nothing here</h2>
      {selected.kind === "library" ? (
        <p className="muted">
          If iCloud Photos was turned on, the iPhone leaves the Camera Roll out of backups, because those photos are kept in
          iCloud. Photos from apps like WhatsApp are usually still in the backup: see <b>From Apps</b> in the sidebar.
        </p>
      ) : (
        <p className="muted">This collection has no photos or videos in this backup.</p>
      )}
    </div>
  );
}
