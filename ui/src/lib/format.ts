import type { Client, Device, EthPort, Point, RawPoint, Snapshot, Station } from "./types";

export const KINDS = ["computer", "phone", "tv", "tablet", "camera", "printer", "console", "nas"] as const;
export type Kind = (typeof KINDS)[number];
/** At this signal or lower, Wi-Fi is worth a warning. */
export const WEAK = -75;

export function errText(e: unknown) {
  const raw = e instanceof Error ? e.message : String(e);
  try { return JSON.parse(raw).message || raw; } catch { return raw; }
}
export function fmtUptime(secs?: number | null) {
  if (secs == null) return null;
  const d = Math.floor(secs / 86400), h = Math.floor((secs % 86400) / 3600), m = Math.floor((secs % 3600) / 60);
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m`;
}
export function fmtBytes(n?: number | null) {
  if (n == null) return "—";
  if (n < 1024) return `${n} B`;
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MB`;
  return `${(n / 1024 ** 3).toFixed(2)} GB`;
}
export function fmtMbps(v?: number | null) {
  return v == null ? "—" : `${v.toFixed(v > 0 && v < 1 ? 2 : 1)} Mbps`;
}
/** The backend stamps events with epoch seconds; older entries may hold a date string. */
export function fmtWhen(at: string | number) {
  const n = Number(at);
  const d = new Date(Number.isFinite(n) ? n * 1000 : at);
  return Number.isNaN(d.getTime()) ? String(at) : d.toLocaleString(document.documentElement.lang, { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
}
export function toPoints(rows: RawPoint[]): Point[] {
  return rows.map((p) => ({ at: p.at, down: p.downloadMbps ?? 0, up: p.uploadMbps ?? 0, gap: p.gap || (p.downloadMbps == null && p.uploadMbps == null) }));
}

export const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
export const has = (text: string, query: string) => text.toLowerCase().includes(query.trim().toLowerCase());
/** The backend names a nameless device "Unnamed", which tells nothing when half the list has it. */
export const known = (name?: string | null) => (!name || name === "Unnamed" || name === "Chưa đặt tên" ? "" : name);
export const nameOf = (d: Device) => known(d.name) || known(d.hostname) || d.ip || d.mac;
/** Some firmwares give the bare number. */
export const withUnit = (value: string | null | undefined, unit: string) => (value && /^-?[\d.]+$/.test(value) ? `${value} ${unit}` : value);
export const clientKey = (c: Client) => c.mac || `${c.parent}:${c.ip}:${c.name}`;
export const isWifi = (d: Device) => d.portType.toLowerCase().includes("wifi") || Boolean(d.ssid);
export const linkUp = (p: EthPort) => /^up$/i.test(p.link);
export const rssiOf = (stations: Station[] | null, mac: string) => stations?.find((s) => same(s.mac, mac))?.rssi;
export const capOk = (snap: Snapshot, key: string) => snap.capabilities[key] !== "unsupported";

/** The icon picked by the owner, or a guess from the name. */
export function kindOf(mac: string, name: string): Kind {
  const saved = localStorage.getItem(`hnd-icon-${mac}`) as Kind | null;
  if (saved && KINDS.includes(saved)) return saved;
  if (/tv|tivi|chromecast/i.test(name)) return "tv";
  if (/phone|android|pixel|galaxy-s/i.test(name)) return "phone";
  if (/ipad|tablet/i.test(name)) return "tablet";
  if (/cam|cctv|nomi/i.test(name)) return "camera";
  if (/print/i.test(name)) return "printer";
  if (/xbox|playstation|ps[45]|console/i.test(name)) return "console";
  if (/nas|server/i.test(name)) return "nas";
  return "computer";
}
export const deviceKind = (d: Device) => kindOf(d.mac, `${d.name} ${d.hostname} ${d.deviceType ?? ""}`);

/** Backend alerts name devices by MAC; show the name the owner knows. */
export function withNames(text: string, devices: Device[]) {
  return text.replace(/(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}/gi, (mac) => {
    const d = devices.find((x) => same(x.mac, mac.replace(/-/g, ":")));
    return d ? nameOf(d) : mac;
  });
}
