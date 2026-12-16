// The sidebar's collections and which items each one shows — modelled on the Photos app.
import type { Album, MediaItem, MediaType } from "./types";

export type CollectionKey =
  | { kind: "library" }
  | { kind: "favorites" }
  | { kind: "deleted" }
  | { kind: "hidden" }
  | { kind: "videos" }
  | { kind: "type"; type: MediaType }
  | { kind: "album"; id: number }
  | { kind: "app"; source: string };

export const CAMERA_ROLL = "Camera Roll";

export const MEDIA_TYPES: { type: MediaType; label: string }[] = [
  { type: "selfie", label: "Selfies" },
  { type: "live", label: "Live Photos" },
  { type: "portrait", label: "Portrait" },
  { type: "panorama", label: "Panoramas" },
  { type: "slomo", label: "Slo-mo" },
  { type: "timelapse", label: "Time-lapse" },
  { type: "burst", label: "Bursts" },
  { type: "screenshot", label: "Screenshots" },
];

export const sameKey = (a: CollectionKey, b: CollectionKey) => JSON.stringify(a) === JSON.stringify(b);

/** Items in the normal library view: not hidden, not deleted, not a Live Photo's video. */
const visible = (i: MediaItem) => !i.live && !i.hidden && !i.trashed;

export function filterItems(items: MediaItem[], key: CollectionKey): MediaItem[] {
  switch (key.kind) {
    case "library":
      return items.filter((i) => visible(i) && i.source === CAMERA_ROLL);
    case "favorites":
      return items.filter((i) => visible(i) && i.favorite);
    case "deleted":
      return items.filter((i) => !i.live && i.trashed);
    case "hidden":
      return items.filter((i) => !i.live && i.hidden && !i.trashed);
    case "videos":
      return items.filter((i) => visible(i) && i.kind === "video" && i.source === CAMERA_ROLL);
    case "type":
      return items.filter((i) => visible(i) && i.types.includes(key.type));
    case "album":
      return items.filter((i) => !i.live && !i.trashed && i.albums.includes(key.id));
    case "app":
      return items.filter((i) => !i.live && i.source === key.source);
  }
}

export function collectionTitle(key: CollectionKey, albums: Album[]): string {
  switch (key.kind) {
    case "library":
      return "Library";
    case "favorites":
      return "Favorites";
    case "deleted":
      return "Recently Deleted";
    case "hidden":
      return "Hidden";
    case "videos":
      return "Videos";
    case "type":
      return MEDIA_TYPES.find((t) => t.type === key.type)?.label ?? "Photos";
    case "album":
      return albums.find((a) => a.id === key.id)?.title ?? "Album";
    case "app":
      return key.source;
  }
}

export interface SidebarCounts {
  library: number;
  favorites: number;
  deleted: number;
  hidden: number;
  videos: number;
  types: Map<MediaType, number>;
  albums: Map<number, number>;
  apps: [string, number][];
}

export function countAll(items: MediaItem[]): SidebarCounts {
  const c: SidebarCounts = {
    library: 0, favorites: 0, deleted: 0, hidden: 0, videos: 0,
    types: new Map(), albums: new Map(), apps: [],
  };
  const apps = new Map<string, number>();
  for (const i of items) {
    if (i.live) continue;
    if (i.source !== CAMERA_ROLL) {
      apps.set(i.source, (apps.get(i.source) ?? 0) + 1);
      continue;
    }
    if (i.trashed) {
      c.deleted++;
      continue;
    }
    for (const a of i.albums) c.albums.set(a, (c.albums.get(a) ?? 0) + 1);
    if (i.hidden) {
      c.hidden++;
      continue;
    }
    c.library++;
    if (i.favorite) c.favorites++;
    if (i.kind === "video") c.videos++;
    for (const t of i.types) c.types.set(t, (c.types.get(t) ?? 0) + 1);
  }
  c.apps = [...apps.entries()].sort((a, b) => b[1] - a[1]);
  return c;
}

/** Where to start: the Library, or the biggest app if the Camera Roll isn't in the backup. */
export function defaultCollection(counts: SidebarCounts): CollectionKey {
  if (counts.library > 0 || counts.apps.length === 0) return { kind: "library" };
  return { kind: "app", source: counts.apps[0][0] };
}
