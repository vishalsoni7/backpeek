import { Minus, Plus, Share } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  collectionTitle, countAll, defaultCollection, filterItems, type CollectionKey,
} from "../lib/collections";
import { dateRange, plural } from "../lib/format";
import type { Album, MediaItem } from "../lib/types";
import { Overview } from "./Overview";
import { PhotoGrid } from "./PhotoGrid";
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
}

export function Library({ backupId, deviceName, items, albums, onBack, onOpenItem, onExport }: Props) {
  const counts = useMemo(() => countAll(items), [items]);
  const [selected, setSelected] = useState<CollectionKey>(() => defaultCollection(counts));
  const [zoom, setZoom] = useState<Zoom>("all");
  const [tileSize, setTileSize] = useState(160);
  const [jumpTo, setJumpTo] = useState<{ label: string; nonce: number } | null>(null);
  const [yearTarget, setYearTarget] = useState<string | null>(null);

  const shown = useMemo(() => filterItems(items, selected), [items, selected]);
  const isLibrary = selected.kind === "library";
  const effectiveZoom: Zoom = isLibrary ? zoom : "all";
  const title = collectionTitle(selected, albums);

  const select = (key: CollectionKey) => {
    setSelected(key);
    setZoom("all");
    setJumpTo(null);
  };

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
                <button key={z} role="tab" aria-selected={zoom === z} className={zoom === z ? "on" : ""} onClick={() => setZoom(z)}>
                  {z === "years" ? "Years" : z === "months" ? "Months" : "All Photos"}
                </button>
              ))}
            </div>
          ) : null}
          <span className="spacer" data-tauri-drag-region />
          <button
            className="btn toolbar-btn"
            disabled={!shown.length}
            onClick={() => onExport(shown, title)}
            title={`Save all ${shown.length.toLocaleString()} items in ${title} to a folder`}
          >
            <Share size={15} /> Export
          </button>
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
            onOpen={(index) => onOpenItem(shown, index)}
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
