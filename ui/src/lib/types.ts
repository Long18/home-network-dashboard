// What the Rust commands return. See src-tauri/src/models.rs and multi.rs.

export type Cap = "available" | "unsupported" | "unknown";

export interface Snapshot {
  authenticated: boolean; username?: string | null; provider: string; demo: boolean;
  router: { reachable: boolean; provider: string; model?: string | null; version?: string | null; url: string };
  lock?: { lockLeft: number; lockAfter: number; loginTimes?: number } | null;
  capabilities: Record<string, Cap>; localMacs?: string[]; theme: string; language: string; sessionExpired: boolean;
  notify: { newDevice: boolean; internet: boolean }; newcomers: string[]; watched: string[]; measureQuality: boolean; schedules: Record<string, Schedule>;
}
/** `days` has Monday in bit 0. Hours are minutes after midnight. */
export interface Schedule { days: number; from: number; to: number; hold: "idle" | "blocked" | "skip" }
export interface Device {
  ip: string; mac: string; name: string; hostname: string; portType: string; deviceType?: string;
  ssid?: string | null; online: boolean; blocked: boolean; protected: boolean;
}
export interface Traffic { warmup: boolean; uploadMbps: number | null; downloadMbps: number | null; sent?: number; received?: number }
export interface System {
  cpuPercent?: number | null; memoryPercent?: number | null; uptimeSecs?: number | null;
  hardwareVersion?: string | null; softwareVersion?: string | null; vendor?: string | null;
  releaseTime?: string | null; serial?: string | null; ontId?: string | null; ontStatus?: string | null; ponMode?: string | null;
}
export interface Station { mac: string; rssi?: number | null; txRate?: number | null; rxRate?: number | null; snr?: number | null; mode?: string | null }
export interface Wan {
  ip?: string | null; dns?: string | null; gateway?: string | null; connected: boolean; mode?: string | null; vlan?: number | null;
  mtu?: number | null; uptimeSecs?: number | null; ipv6?: string | null; ipv6Dns?: string | null; ddns?: string | null; ntp?: string | null;
}
export interface Optic { link: string; rxPower: string; txPower: string; temperature: string; voltage?: string | null; bias?: string | null }
export interface Radio { id: string; ssid: string; channel?: number | null; enabled: boolean; encryption?: string | null }
export interface EthPort { port: number; link: string; speed: string; rxErrors?: number | null; txErrors?: number | null; rxBytes?: number | null; txBytes?: number | null }
export interface Lease { ip: string; hostname: string; mac: string }
export interface Alert { kind: string; message: string; severity: string; mac?: string | null }
export interface NetEvent { at: string; message: string }
export interface SsidTraffic { ssid: string; downloadMbps?: number | null; uploadMbps?: number | null; sent?: number; received?: number }
export interface Destinations {
  message?: string | null; capability: Cap; source?: string | null;
  items: { host: string; ip: string; device?: string | null; proto?: string | null }[];
}
export interface RawPoint { at: number; downloadMbps?: number | null; uploadMbps?: number | null; gap: boolean }
export interface Series { name: string; points: RawPoint[] }
export interface History {
  points: RawPoint[]; note?: string | null; ssid?: Series[]; lan?: Series[];
  peakDownloadMbps?: number | null; peakUploadMbps?: number | null; downloadedBytes?: number; uploadedBytes?: number;
}
export interface Ping { ms: number | null; jitter: number | null; loss: number }
export type Place = "home" | "line" | "outside";
export interface Quality {
  points: { at: number; home: Ping; line: Ping | null; outside: Ping }[];
  home: Ping | null; line: Ping | null; outside: Ping | null; minutes: number;
  troubles: { at: number; place: Place; loss: number }[]; verdict: Place | null;
}
export interface Point { at: number; down: number; up: number; gap?: boolean }
export interface Update { current: string; latest?: string | null; newer: boolean; notes?: string | null }

/* Whole network: the main router plus the ones added by hand */
export interface Port {
  name: string; up: boolean; speed: string; downBytes: number | null; upBytes: number | null;
  downMbps: number | null; upMbps: number | null; errors: number | null;
}
export interface RouterNode {
  id: string; parent: string; source: string; name: string; kind: string; role: string;
  ip: string; mac: string; model: string; firmware: string; status: string; error: string;
  warnings: string[]; updatedAt: number | null; cpu: string; memory: number | null;
  uptime: number | null; connection: string; rssi: number | null; linkSpeed: string;
  latencyMs: number | null; downloadMbps: number | null; uploadMbps: number | null;
  ports: Port[]; wireless: { id: string; ssid: string; enabled: boolean; channel: number | null; band: string }[];
  history: { down: number; up: number }[];
}
export interface Client {
  mac: string; name: string; ip: string; ips: string[]; parent: string; connection: string;
  ssid: string; online: boolean; stale: boolean; rssi: number | null;
  downloadMbps: number | null; uploadMbps: number | null; connectedSecs: number | null;
  mode: string; sources: string[];
}
export interface RouterConfig { id: string; name: string; url: string; kind: string; username: string; parent: string; mac: string; sessionOnly?: boolean }
export interface FoundRouter { ip: string; url: string; kind: string; name: string; parent: string }
export interface Network { nodes: RouterNode[]; clients: Client[]; routers: RouterConfig[] }
/** The key the whole network is cached under. */
export const NETWORK_ARGS = { force: false };
