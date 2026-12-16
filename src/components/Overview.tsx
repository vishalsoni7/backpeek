// The "Years" and "Months" views of the Library: one card per period with a cover photo.
import { monthLabel, plural, yearLabel } from "../lib/format";
import type { MediaItem } from "../lib/types";
import { Thumb } from "./PhotoGrid";

interface Group {
  label: string;
  cover: MediaItem;
  count: number;
  photos: number;
  videos: number;
}

function group(items: MediaItem[], labelOf: (ts: number) => string): Group[] {
  const groups: Group[] = [];
  for (const item of items) {
    const label = labelOf(item.ts);
    let g = groups[groups.length - 1];
    if (!g || g.label !== label) {
      g = { label, cover: item, count: 0, photos: 0, videos: 0 };
      groups.push(g);
    }
    g.count++;
    if (item.kind === "video") g.videos++;
    else g.photos++;
    // Prefer a favorite photo as the cover, otherwise the first photo.
    if (item.kind === "photo" && (g.cover.kind === "video" || (item.favorite && !g.cover.favorite))) g.cover = item;
  }
  return groups;
}

interface Props {
  backupId: string;
  items: MediaItem[];
  by: "years" | "months";
  onPick: (label: string) => void;
}

export function Overview({ backupId, items, by, onPick }: Props) {
  const groups = group(items, by === "years" ? yearLabel : monthLabel);
  return (
    <div className="overview-scroll">
      <div className={`overview ${by}`}>
        {groups.map((g) => (
          <button key={g.label} className="period" data-year={yearLabel(g.cover.ts)} onClick={() => onPick(g.label)}>
            <Thumb backupId={backupId} item={g.cover} />
            <span className="period-text">
              <span className="period-title">{g.label}</span>
              <span className="period-count">
                {[g.photos ? plural(g.photos, "photo") : "", g.videos ? plural(g.videos, "video") : ""]
                  .filter(Boolean)
                  .join(", ")}
              </span>
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
