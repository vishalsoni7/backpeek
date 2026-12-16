import {
  AppWindow, Aperture, BookImage, ChevronDown, ChevronLeft, CircleDot, EyeOff, GalleryHorizontal, Gauge,
  Heart, Hourglass, Images, Layers, MessageCircle, Smartphone, SquareUser, Trash2, Video, type LucideIcon,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import { MEDIA_TYPES, sameKey, type CollectionKey, type SidebarCounts } from "../lib/collections";
import type { Album, MediaType } from "../lib/types";

const TYPE_ICONS: Record<MediaType, LucideIcon> = {
  selfie: SquareUser,
  live: CircleDot,
  portrait: Aperture,
  panorama: GalleryHorizontal,
  slomo: Gauge,
  timelapse: Hourglass,
  burst: Layers,
  screenshot: Smartphone,
};

const CHAT_APPS = ["WhatsApp", "Telegram", "Messages", "Messenger", "Snapchat", "Instagram"];

interface Props {
  deviceName: string;
  counts: SidebarCounts;
  albums: Album[];
  selected: CollectionKey;
  onSelect: (key: CollectionKey) => void;
  onBack: () => void;
}

export function Sidebar({ deviceName, counts, albums, selected, onSelect, onBack }: Props) {
  const item = (key: CollectionKey, Icon: LucideIcon, label: string, count?: number) => (
    <button
      key={JSON.stringify(key)}
      className={`side-item${sameKey(key, selected) ? " on" : ""}`}
      onClick={() => onSelect(key)}
    >
      <Icon size={17} strokeWidth={1.8} className="side-icon" />
      <span className="side-label">{label}</span>
      {count !== undefined ? <span className="side-count">{count.toLocaleString()}</span> : null}
    </button>
  );

  const types = MEDIA_TYPES.filter((t) => (counts.types.get(t.type) ?? 0) > 0);
  const albumsWithItems = albums.filter((a) => (counts.albums.get(a.id) ?? 0) > 0);

  return (
    <nav className="sidebar">
      <div className="sidebar-top" data-tauri-drag-region />
      <button className="side-back" onClick={onBack} title="Back to all backups">
        <ChevronLeft size={15} /> Backups
      </button>
      <div className="side-device" title={deviceName}>{deviceName}</div>

      <Section title="Photos">
        {item({ kind: "library" }, Images, "Library", counts.library)}
        {counts.favorites ? item({ kind: "favorites" }, Heart, "Favorites", counts.favorites) : null}
        {counts.deleted ? item({ kind: "deleted" }, Trash2, "Recently Deleted", counts.deleted) : null}
        {counts.hidden ? item({ kind: "hidden" }, EyeOff, "Hidden", counts.hidden) : null}
      </Section>

      {counts.videos || types.length ? (
        <Section title="Media Types" collapsible>
          {counts.videos ? item({ kind: "videos" }, Video, "Videos", counts.videos) : null}
          {types.map((t) => item({ kind: "type", type: t.type }, TYPE_ICONS[t.type], t.label, counts.types.get(t.type)))}
        </Section>
      ) : null}

      {albumsWithItems.length ? (
        <Section title="Albums" collapsible>
          {albumsWithItems.map((a) => item({ kind: "album", id: a.id }, BookImage, a.title, counts.albums.get(a.id)))}
        </Section>
      ) : null}

      {counts.apps.length ? (
        <Section title="From Apps" collapsible>
          {counts.apps.map(([source, n]) =>
            item({ kind: "app", source }, CHAT_APPS.includes(source) ? MessageCircle : AppWindow, source, n),
          )}
        </Section>
      ) : null}
    </nav>
  );
}

function Section({ title, collapsible, children }: { title: string; collapsible?: boolean; children: ReactNode }) {
  const [open, setOpen] = useState(true);
  return (
    <div className="side-section">
      {collapsible ? (
        <button className="side-heading" onClick={() => setOpen(!open)} aria-expanded={open}>
          {title}
          <ChevronDown size={13} className={`side-chevron${open ? "" : " closed"}`} />
        </button>
      ) : (
        <div className="side-heading">{title}</div>
      )}
      {open ? children : null}
    </div>
  );
}
