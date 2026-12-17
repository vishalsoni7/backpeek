const MODEL_NAMES: Record<string, string> = {
  "iPhone12,1": "iPhone 11", "iPhone12,3": "iPhone 11 Pro", "iPhone12,5": "iPhone 11 Pro Max",
  "iPhone13,1": "iPhone 12 mini", "iPhone13,2": "iPhone 12", "iPhone13,3": "iPhone 12 Pro", "iPhone13,4": "iPhone 12 Pro Max",
  "iPhone14,4": "iPhone 13 mini", "iPhone14,5": "iPhone 13", "iPhone14,2": "iPhone 13 Pro", "iPhone14,3": "iPhone 13 Pro Max",
  "iPhone14,7": "iPhone 14", "iPhone14,8": "iPhone 14 Plus", "iPhone15,2": "iPhone 14 Pro", "iPhone15,3": "iPhone 14 Pro Max",
  "iPhone15,4": "iPhone 15", "iPhone15,5": "iPhone 15 Plus", "iPhone16,1": "iPhone 15 Pro", "iPhone16,2": "iPhone 15 Pro Max",
  "iPhone17,3": "iPhone 16", "iPhone17,4": "iPhone 16 Plus", "iPhone17,1": "iPhone 16 Pro", "iPhone17,2": "iPhone 16 Pro Max",
};

export const modelName = (model: string | null) =>
  model ? MODEL_NAMES[model] ?? model : "Unknown device";

/** "3 years ago", "yesterday" */
export function relativeTime(iso: string | null) {
  if (!iso) return "";
  const seconds = (new Date(iso).getTime() - Date.now()) / 1000;
  const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ["year", 31536000], ["month", 2592000], ["week", 604800], ["day", 86400], ["hour", 3600], ["minute", 60],
  ];
  const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
  for (const [unit, s] of units) {
    if (Math.abs(seconds) >= s) return rtf.format(Math.round(seconds / s), unit);
  }
  return "just now";
}

export const formatDate = (iso: string | null) =>
  iso
    ? new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })
    : "Unknown date";

/** "1 photo", "12 photos" */
export const plural = (n: number, word: string) => `${n.toLocaleString()} ${n === 1 ? word : `${word}s`}`;

export function formatSize(bytes: number) {
  if (!bytes) return "";
  const units = ["B", "KB", "MB", "GB"];
  let i = 0;
  let n = bytes;
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toFixed(i ? 1 : 0)} ${units[i]}`;
}

export const formatTs = (ts: number) =>
  ts ? new Date(ts * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : "Unknown date";

export const monthLabel = (ts: number) =>
  ts ? new Date(ts * 1000).toLocaleDateString(undefined, { month: "long", year: "numeric" }) : "Unknown date";

export const dayLabel = (ts: number) =>
  ts ? new Date(ts * 1000).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" }) : "Unknown date";

export const timeLabel = (ts: number) =>
  ts ? new Date(ts * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" }) : "";

export const yearLabel = (ts: number) => (ts ? String(new Date(ts * 1000).getFullYear()) : "Unknown");

export function formatDuration(seconds: number) {
  if (!seconds) return "";
  const s = Math.round(seconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${r}` : `${m}:${r}`;
}

export function dateRange(items: { ts: number }[]) {
  let min = Infinity;
  let max = -Infinity;
  for (const i of items) {
    if (!i.ts) continue;
    if (i.ts < min) min = i.ts;
    if (i.ts > max) max = i.ts;
  }
  if (min === Infinity) return "";
  const fmt = (t: number) => new Date(t * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  return fmt(min) === fmt(max) ? fmt(min) : `${fmt(min)} – ${fmt(max)}`;
}
