import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";

type Cap = "available" | "unsupported" | "unknown";
type Page =
  | "overview"
  | "map"
  | "devices"
  | "blocked"
  | "traffic"
  | "qos"
  | "wireless"
  | "dhcp"
  | "firewall"
  | "parental"
  | "guest"
  | "wan"
  | "status"
  | "mesh"
  | "log"
  | "settings";

interface Snapshot {
  authenticated: boolean;
  username?: string | null;
  provider: string;
  demo: boolean;
  router: { reachable: boolean; provider: string; model?: string | null; version?: string | null; url: string };
  lock?: { lockLeft: number; lockAfter: number; loginTimes?: number; failStat?: number } | null;
  capabilities: Record<string, Cap>;
  localMacs: string[];
  protected: string[];
  theme: string;
}

interface Device {
  ip: string;
  mac: string;
  name: string;
  hostname: string;
  portType: string;
  deviceType?: string;
  ssid?: string | null;
  online: boolean;
  blocked: boolean;
  protected: boolean;
}

interface Traffic {
  warmup: boolean;
  uploadMbps: number | null;
  downloadMbps: number | null;
  kind: string;
  sent?: number;
  received?: number;
}

const ICONS: Record<string, string> = {
  overview: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/></svg>`,
  map: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="5" r="2"/><circle cx="5" cy="19" r="2"/><circle cx="19" cy="19" r="2"/><path d="M12 7v4M12 11H5v6M12 11h7v6"/></svg>`,
  devices: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="4" y="5" width="16" height="11" rx="2"/><path d="M8 19h8"/></svg>`,
  blocked: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="8"/><path d="M7 7l10 10"/></svg>`,
  traffic: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="8"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>`,
  qos: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M4 18V9M10 18V5M16 18v-7M20 18H3"/></svg>`,
  wireless: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M5 10a10 10 0 0 1 14 0M8 13a6 6 0 0 1 8 0"/><circle cx="12" cy="17" r="1.4"/></svg>`,
  dhcp: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="4" y="6" width="16" height="12" rx="2"/><path d="M8 10h8M8 14h5"/></svg>`,
  firewall: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M12 3l8 4v5c0 5-3.5 8-8 9-4.5-1-8-4-8-9V7z"/></svg>`,
  parental: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="9" cy="8" r="3"/><circle cx="16" cy="9" r="2.4"/><path d="M4 19c.6-3 2.6-5 5-5s4.4 2 5 5M14 19c.4-2 1.6-3.4 3.2-3.4 1.5 0 2.7 1.2 3.3 3.4"/></svg>`,
  guest: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M5 11a10 10 0 0 1 14 0M8 14a6 6 0 0 1 8 0"/><circle cx="12" cy="18" r="1.3"/></svg>`,
  wan: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="8"/><path d="M3 12h18M12 4a12 12 0 0 1 0 16M12 4a12 12 0 0 0 0 16"/></svg>`,
  status: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M4 16l4-5 3 3 5-7 4 5"/></svg>`,
  mesh: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="6" cy="12" r="2.2"/><circle cx="18" cy="7" r="2.2"/><circle cx="18" cy="17" r="2.2"/><path d="M8 12h6M16.2 8.6 8.8 11.2M16.2 15.4 8.8 12.8"/></svg>`,
  log: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M7 4h10v16H7zM10 8h4M10 12h4M10 16h3"/></svg>`,
  settings: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="3"/><path d="M12 3v2M12 19v2M4.9 6.3l1.4 1.4M17.7 16.3l1.4 1.4M3 12h2M19 12h2M4.9 17.7l1.4-1.4M17.7 7.7l1.4-1.4"/></svg>`,
  logout: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M10 7V5a2 2 0 0 1 2-2h7v18h-7a2 2 0 0 1-2-2v-2M4 12h10M11 9l3 3-3 3"/></svg>`,
};

const KINDS = [
  ["computer", "Computer"],
  ["phone", "Phone"],
  ["tv", "TV / Streamer"],
  ["tablet", "Tablet"],
  ["camera", "Camera / CCTV"],
  ["printer", "Printer"],
  ["console", "Game console"],
  ["nas", "Server / NAS"],
] as const;

const KIND_SVG: Record<string, string> = {
  computer: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="5" width="18" height="12" rx="2"/><path d="M8 19h8"/></svg>`,
  phone: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="8" y="3" width="8" height="18" rx="2"/></svg>`,
  tv: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="6" width="18" height="12" rx="2"/><path d="M8 20h8"/></svg>`,
  tablet: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="6" y="3" width="12" height="18" rx="2"/></svg>`,
  camera: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M4 8h4l2-2h4l2 2h4v11H4z"/><circle cx="12" cy="13" r="3"/></svg>`,
  printer: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M7 8V4h10v4M6 17H4V9h16v8h-2"/><rect x="7" y="14" width="10" height="6"/></svg>`,
  console: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="8" width="18" height="9" rx="4"/><path d="M8 12h3M9.5 10.5v3M16 12h.01M18 14h.01"/></svg>`,
  nas: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="5" y="3" width="14" height="18" rx="2"/><path d="M8 8h8M8 12h8M8 16h5"/></svg>`,
};

const app = document.querySelector("#app")!;
let page: Page = "overview";
let snap: Snapshot | null = null;
let devices: Device[] = [];
let error = "";
let search = "";
let trafficTimer: number | undefined;
let statusTimer: number | undefined;
let updateBanner = "";
let collapsed = localStorage.getItem("hnd-rail") === "1";
let menuOpen = false;
let paletteOpen = false;
let paletteQuery = "";
let selectedMac = "";
let lastTraffic: Traffic | null = null;
let lastSystem: { cpuPercent?: number | null; uptimeSecs?: number | null; memoryPercent?: number | null; memoryUsedKb?: number | null; memoryTotalKb?: number | null } | null = null;
let lastStations: { mac: string; rssi?: number | null; txRate?: number | null; rxRate?: number | null }[] = [];
let samples: { down: number; up: number }[] = [];
let peakDown = 0;
let peakUp = 0;

function applyTheme(theme: string) {
  const dark = theme === "dark" || (theme === "auto" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

function parseErr(e: unknown): string {
  const raw = String(e);
  try {
    const parsed = JSON.parse(raw);
    return parsed.message || raw;
  } catch {
    return raw;
  }
}

function esc(value: string) {
  return value.replace(/[&<>"']/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[ch] || ch);
}

async function refreshSnap() {
  snap = await invoke<Snapshot>("get_snapshot");
  applyTheme(snap.theme || "auto");
}

async function loadDevices() {
  if (!snap?.authenticated) {
    devices = [];
    return;
  }
  devices = await invoke<Device[]>("list_devices");
}

function cap(name: string): Cap {
  return (snap?.capabilities?.[name] as Cap) || "unknown";
}

function isOpenWrt(): boolean {
  return snap?.provider === "openwrt" || snap?.provider === "mock-openwrt";
}

function navHtml() {
  const items = navItems().filter((i) => i.show);
  const general = new Set(["overview", "map", "devices", "traffic", "blocked", "parental", "guest"]);
  const row = (i: { id: Page; label: string }) =>
    `<button data-page="${i.id}" class="${page === i.id ? "active" : ""}">${ICONS[i.id]}<span class="nav-label">${i.label}</span></button>`;
  return `<div class="nav-group">General</div>${items.filter((i) => general.has(i.id)).map(row).join("")}<div class="nav-group">Advanced</div>${items
    .filter((i) => !general.has(i.id))
    .map(row)
    .join("")}`;
}

function navItems(): { id: Page; label: string; show: boolean }[] {
  return [
    { id: "overview", label: "Overview", show: true },
    { id: "map", label: "Network Map", show: true },
    { id: "devices", label: "Devices", show: true },
    { id: "traffic", label: "Traffic Map", show: true },
    { id: "blocked", label: "Blocked", show: cap("macFilter") !== "unsupported" },
    { id: "parental", label: "Parental", show: cap("parental") === "available" },
    { id: "guest", label: "Guest Network", show: cap("guest") === "available" },
    { id: "wireless", label: "Wireless", show: isOpenWrt() || cap("wireless") === "available" },
    { id: "wan", label: "Internet (WAN)", show: cap("wanTraffic") === "available" },
    { id: "dhcp", label: "DHCP & DNS", show: isOpenWrt() || cap("dhcp") === "available" },
    { id: "firewall", label: "Firewall", show: isOpenWrt() || cap("firewall") === "available" || cap("portForward") === "available" },
    { id: "qos", label: "QoS", show: cap("qosDscp") !== "unsupported" || isOpenWrt() },
    { id: "status", label: "Status", show: true },
    { id: "mesh", label: "Mesh Wi-Fi", show: cap("mesh") === "available" },
    { id: "log", label: "System Log", show: true },
    { id: "settings", label: "Settings", show: true },
  ];
}

function confirmAction(message: string): boolean {
  return window.confirm(message);
}

function fmtWhen(at: string) {
  const n = Number(at);
  if (!Number.isFinite(n) || n < 1_000_000_000) return at;
  return new Date(n * 1000).toLocaleString();
}

function fmtUptime(secs?: number | null) {
  if (secs == null) return "Not reported";
  const d = Math.floor(secs / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  const m = Math.floor((secs % 3600) / 60);
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m`;
}

function cpuLabel() {
  return lastSystem?.cpuPercent == null ? "CPU Not reported" : `CPU ${lastSystem.cpuPercent}%`;
}

function ramLabel() {
  if (lastSystem?.memoryPercent != null) return `RAM ${lastSystem.memoryPercent}%`;
  return lastSystem?.memoryTotalKb == null ? "RAM Not reported" : `RAM ${Math.round(lastSystem.memoryTotalKb / 1024)} MB`;
}

function ramMetric() {
  if (lastSystem?.memoryPercent != null) return `${lastSystem.memoryPercent}%`;
  if (lastSystem?.memoryTotalKb == null) return "Not reported";
  return `${Math.round((lastSystem.memoryUsedKb || 0) / 1024)} / ${Math.round(lastSystem.memoryTotalKb / 1024)} MB`;
}

function stationFor(mac: string) {
  return lastStations.find((s) => s.mac.toLowerCase() === mac.toLowerCase());
}

async function pullStations() {
  if (!snap?.authenticated) {
    lastStations = [];
    return;
  }
  try {
    lastStations = await invoke("get_stations");
  } catch {
    lastStations = [];
  }
}

function uptimeLabel() {
  return lastSystem?.uptimeSecs == null ? "Uptime Not reported" : `Uptime ${fmtUptime(lastSystem.uptimeSecs)}`;
}

async function pullSystem() {
  if (!snap?.authenticated) {
    lastSystem = null;
    return;
  }
  try {
    lastSystem = await invoke("get_system");
  } catch {
    lastSystem = null;
  }
}

function fmtMbps(value: number | null | undefined, warmup: boolean) {
  if (warmup) return "Warmup";
  if (value == null) return "Unsupported";
  return `${value.toFixed(1)} Mbps`;
}

function fmtBytes(n?: number) {
  if (n == null) return "Unsupported";
  if (n < 1024) return `${n} B`;
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MB`;
  return `${(n / 1024 ** 3).toFixed(2)} GB`;
}

function deviceKind(d: Device) {
  const saved = localStorage.getItem(`hnd-icon-${d.mac}`);
  if (saved) return saved;
  const n = `${d.name} ${d.hostname} ${d.deviceType || ""}`.toLowerCase();
  if (/tv|tivi|chromecast/.test(n)) return "tv";
  if (/phone|iphone|android|pixel/.test(n)) return "phone";
  if (/ipad|tablet/.test(n)) return "tablet";
  if (/cam|cctv/.test(n)) return "camera";
  if (/print/.test(n)) return "printer";
  if (/xbox|playstation|ps5|console/.test(n)) return "console";
  if (/nas|server/.test(n)) return "nas";
  return "computer";
}

function isWifi(d: Device) {
  return /wifi|wlan|2\.4|5g/i.test(`${d.portType} ${d.ssid || ""}`);
}

function groupName(d: Device) {
  if (d.ssid) return d.ssid;
  return isWifi(d) ? "Wi-Fi" : "LAN";
}

async function pullTraffic() {
  try {
    lastTraffic = await invoke<Traffic>("get_traffic");
    if (!lastTraffic.warmup && lastTraffic.downloadMbps != null && lastTraffic.uploadMbps != null) {
      samples.push({ down: lastTraffic.downloadMbps, up: lastTraffic.uploadMbps });
      if (samples.length > 40) samples.shift();
      peakDown = Math.max(peakDown, lastTraffic.downloadMbps);
      peakUp = Math.max(peakUp, lastTraffic.uploadMbps);
    }
  } catch {
    lastTraffic = null;
  }
}

function areaChart() {
  if (samples.length < 2) return `<p class="muted">The chart appears after a few WAN samples. Rates are not invented.</p>`;
  const w = 560;
  const h = 168;
  const max = Math.max(1, ...samples.map((s) => Math.max(s.down, s.up)));
  const pts = (key: "down" | "up") =>
    samples.map((s, i) => `${(i / (samples.length - 1)) * w},${h - (s[key] / max) * (h - 16) - 8}`);
  const area = (key: "down" | "up", color: string) => {
    const line = pts(key);
    return `<polygon fill="${color}" fill-opacity=".18" points="0,${h} ${line.join(" ")} ${w},${h}"/><polyline fill="none" stroke="${color}" stroke-width="2" points="${line.join(" ")}"/>`;
  };
  return `<svg class="chart" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">${area("down", "#22c55e")}${area("up", "#3b82f6")}</svg>
    <div class="statline"><span>Last ${samples.length} samples</span><span>max ${max.toFixed(1)} Mbps</span></div>`;
}

async function boot() {
  await refreshSnap();
  try {
    await invoke("detect_router", { demo: null });
    await refreshSnap();
  } catch (e) {
    error = parseErr(e);
  }
  try {
    const update = await invoke<{ newer: boolean; latest?: string }>("check_update");
    if (update.newer) updateBanner = `Version ${update.latest} is available. Open Releases to download.`;
  } catch {
    /* offline is fine */
  }
  render();
}

function headerChips() {
  return `
    <button class="chip searchchip" id="open-palette">Search <kbd>⌘K</kbd></button>
    <span class="chip"><i class="dot ${snap?.router.reachable ? "on" : "off"}"></i>${snap?.router.reachable ? "Online" : "Offline"}</span>
    <span class="chip hide-sm" id="cpu-chip">${cpuLabel()}</span>
    <span class="chip hide-sm" id="ram-chip">${ramLabel()}</span>
    <span class="chip" id="wan-chip">↓ ${fmtMbps(lastTraffic?.downloadMbps, Boolean(lastTraffic?.warmup))} · ↑ ${fmtMbps(lastTraffic?.uploadMbps, Boolean(lastTraffic?.warmup))}</span>
    <span class="chip hide-sm" id="uptime-chip">${uptimeLabel()}</span>
    <button class="iconbtn" id="theme-toggle" title="Toggle theme">${document.documentElement.dataset.theme === "dark" ? "☀" : "☾"}</button>
    <button class="help" id="help" title="Help">?</button>
  `;
}

function render() {
  if (!snap) {
    app.innerHTML = `<p class="muted" style="padding:24px">Loading…</p>`;
    return;
  }
  if (!snap.authenticated) {
    app.innerHTML = loginView();
    bindLogin();
    return;
  }
  app.innerHTML = `
    <div class="shell ${collapsed ? "collapsed" : ""} ${menuOpen ? "menu-open" : ""}">
      <aside class="sidebar">
        <div class="brand">
          <div class="logo">H</div>
          <div><strong>Home Network</strong><span>${esc(snap.router.model || snap.provider)}</span></div>
        </div>
        <nav class="nav">${navHtml()}</nav>
        <div class="side-foot"><button id="logout">${ICONS.logout}<span class="nav-label">Log out</span></button></div>
      </aside>
      <div class="workspace">
        <header class="topbar">
          <button class="iconbtn" id="rail" title="Collapse sidebar">${collapsed ? "›" : "‹"}</button>
          <button class="iconbtn" id="menu" title="Menu">☰</button>
          <div class="grow"><h2>${pageTitle()}</h2></div>
          ${headerChips()}
        </header>
        <main class="main">
          ${updateBanner ? `<div class="banner" id="update-banner">${updateBanner}</div>` : ""}
          ${error ? `<p class="bad">${esc(error)}</p>` : ""}
          <div id="page"></div>
        </main>
      </div>
    </div>
    <dialog id="help-dialog">
      <h3>Help</h3>
      <p>DSCP is not an Mbps cap. Kick is a temporary disconnect. This computer is protected from kick and block. Destinations appear only when the router exposes conntrack, DNS, or a session table. CPU, memory percent, uptime, WAN address, Wi-Fi signal, and Ethernet ports appear when the modem status pages expose them. Per-device internet traffic, usage history, and country maps stay Unsupported when the firmware does not provide them.</p>
      <form method="dialog"><button class="btn">Close</button></form>
    </dialog>
    ${paletteOpen ? paletteView() : ""}
    ${selectedMac ? deviceDialog() : ""}
  `;
  bindShell();
}

function pageTitle() {
  return navItems().find((i) => i.id === page)?.label || "";
}

function paletteView() {
  const q = paletteQuery.toLowerCase();
  const items = navItems().filter((i) => i.show && (!q || i.label.toLowerCase().includes(q)));
  return `<div class="palette" id="palette"><div class="palette-box"><input id="palette-q" placeholder="Search pages…" value="${esc(paletteQuery)}" />${items
    .map((i, idx) => `<button data-page="${i.id}" class="${idx === 0 ? "active" : ""}"><span>${ICONS[i.id]} ${i.label}</span><span class="muted">PAGE</span></button>`)
    .join("")}<div class="palette-foot">↑↓ move · ↵ open · esc close</div></div></div>`;
}

function deviceDialog() {
  const d = devices.find((x) => x.mac === selectedMac);
  if (!d) return "";
  const kind = deviceKind(d);
  return `<div class="modal" id="device-dialog"><div class="modal-card">
    <div class="row"><div class="avatar">${KIND_SVG[kind] || KIND_SVG.computer}</div><div><h3 style="margin:0">${esc(d.name)}</h3><div class="muted">${d.online ? "Online" : "Idle"}</div></div></div>
    <div class="kv">
      <span>Connected via</span><div>${esc(d.ssid || d.portType || "LAN")}</div>
      <span>IPv4</span><div>${esc(d.ip)}</div>
      <span>MAC</span><div>${esc(d.mac)}</div>
      <span>Signal</span><div>${stationFor(d.mac)?.rssi == null ? "Not reported" : `${stationFor(d.mac)?.rssi} dBm`}</div>
      <span>Link rate</span><div>${stationFor(d.mac)?.txRate == null ? "Not reported" : `TX ${stationFor(d.mac)?.txRate} · RX ${stationFor(d.mac)?.rxRate ?? "—"} Mbit/s`}</div>
      <span>Traffic now</span><div>Unsupported</div>
      <span>Data used</span><div>Unsupported</div>
      <span>Detected as</span><div>${esc(d.deviceType || kind)} · ${esc(d.hostname || d.name)}</div>
    </div>
    <label>Name<input id="device-name" value="${esc(d.name)}" /></label>
    <div class="icon-grid">${KINDS.map(([id, label]) => `<button data-icon="${id}" class="${kind === id ? "on" : ""}">${KIND_SVG[id]}${label}</button>`).join("")}</div>
    <div class="row">
      ${cap("kick") === "unsupported" || d.protected ? "" : `<button class="btn" id="device-kick">Disconnect</button>`}
      ${cap("macFilter") === "unsupported" || d.protected ? "" : `<button class="btn danger" id="device-block">${d.blocked ? "Unblock" : "Block…"}</button>`}
      <span style="flex:1"></span>
      <button class="btn" id="device-cancel">Cancel</button>
      <button class="btn primary" id="device-save">Save</button>
    </div>
  </div></div>`;
}

function bindShell() {
  document.querySelectorAll<HTMLButtonElement>("[data-page]").forEach((btn) => {
    btn.onclick = async () => {
      page = btn.dataset.page as Page;
      error = "";
      paletteOpen = false;
      menuOpen = false;
      window.clearInterval(trafficTimer);
      await renderPage();
    };
  });
  document.querySelector("#logout")?.addEventListener("click", async () => {
    window.clearInterval(statusTimer);
    window.clearInterval(trafficTimer);
    await invoke("logout");
    try {
      await invoke("detect_router", { demo: null });
    } catch (e) {
      error = parseErr(e);
    }
    samples = [];
    peakDown = 0;
    peakUp = 0;
    await refreshSnap();
    render();
  });
  document.querySelector("#help")?.addEventListener("click", () => {
    (document.querySelector("#help-dialog") as HTMLDialogElement).showModal();
  });
  document.querySelector("#update-banner")?.addEventListener("click", async () => {
    await openUrl("https://github.com/Long18/home-network-dashboard/releases");
  });
  document.querySelector("#rail")?.addEventListener("click", () => {
    collapsed = !collapsed;
    localStorage.setItem("hnd-rail", collapsed ? "1" : "0");
    render();
    void renderPage();
  });
  document.querySelector("#menu")?.addEventListener("click", () => {
    menuOpen = !menuOpen;
    render();
    void renderPage();
  });
  document.querySelector("#theme-toggle")?.addEventListener("click", async () => {
    const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
    await invoke("save_settings", { routerUrl: snap?.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap?.router.url, provider: "auto", theme: next });
    await refreshSnap();
    render();
    void renderPage();
  });
  document.querySelector("#open-palette")?.addEventListener("click", () => {
    paletteOpen = true;
    render();
    void renderPage();
    document.querySelector<HTMLInputElement>("#palette-q")?.focus();
  });
  document.querySelector("#palette")?.addEventListener("click", (ev) => {
    if (ev.target === ev.currentTarget) {
      paletteOpen = false;
      render();
      void renderPage();
    }
  });
  document.querySelector("#palette-q")?.addEventListener("input", (ev) => {
    paletteQuery = (ev.target as HTMLInputElement).value;
    render();
    void renderPage();
    document.querySelector<HTMLInputElement>("#palette-q")?.focus();
  });
  bindDeviceDialog();
}

function bindDeviceDialog() {
  document.querySelector("#device-cancel")?.addEventListener("click", () => {
    selectedMac = "";
    render();
    void renderPage();
  });
  document.querySelector("#device-save")?.addEventListener("click", async () => {
    const name = (document.querySelector("#device-name") as HTMLInputElement).value.trim();
    if (name) await invoke("set_nickname", { mac: selectedMac, name });
    selectedMac = "";
    await loadDevices();
    await renderPage();
  });
  document.querySelectorAll<HTMLButtonElement>("[data-icon]").forEach((btn) => {
    btn.onclick = () => {
      localStorage.setItem(`hnd-icon-${selectedMac}`, btn.dataset.icon || "computer");
      render();
      void renderPage();
    };
  });
  document.querySelector("#device-kick")?.addEventListener("click", async () => {
    if (!confirmAction("Disconnect this device for a moment? It may reconnect.")) return;
    await invoke("kick_device", { mac: selectedMac });
    selectedMac = "";
    await renderPage();
  });
  document.querySelector("#device-block")?.addEventListener("click", async () => {
    const d = devices.find((x) => x.mac === selectedMac);
    if (!d) return;
    if (!confirmAction(d.blocked ? "Unblock this MAC?" : "Block this MAC from the network?")) return;
    await invoke("set_block", { mac: selectedMac, block: !d.blocked });
    selectedMac = "";
    await renderPage();
  });
}

async function renderPage() {
  render();
  const root = document.querySelector("#page");
  if (!root) return;
  try {
    if (page === "overview") await overview(root);
    else if (page === "map") await mapView(root);
    else if (page === "devices") await devicesView(root, false);
    else if (page === "blocked") await devicesView(root, true);
    else if (page === "traffic") await trafficView(root);
    else if (page === "qos") await qosView(root);
    else if (page === "wireless") await wirelessView(root);
    else if (page === "dhcp") await dhcpView(root);
    else if (page === "firewall") await firewallView(root);
    else if (page === "parental") await parentalView(root);
    else if (page === "guest") await guestView(root);
    else if (page === "wan") await wanView(root);
    else if (page === "status") await statusView(root);
    else if (page === "mesh") await meshView(root);
    else if (page === "log") await logView(root);
    else await settingsView(root);
  } catch (e) {
    root.innerHTML = `<div class="card bad">${esc(parseErr(e))}</div>`;
  }
}

function loginView() {
  const locked = Boolean(snap?.lock?.lockLeft);
  const remaining = snap?.lock ? Math.max(0, (snap.lock.lockAfter || 3) - (snap.lock.loginTimes || 0)) : null;
  const lock = locked
    ? `<p class="warn">Modem is locked for ${snap?.lock?.lockLeft}s.</p>`
    : remaining != null && (snap?.lock?.loginTimes || 0) > 0
      ? `<p class="warn">${remaining} login attempts left before the modem locks.</p>`
      : "";
  const unsupported = snap?.router.provider === "unsupported" || (!snap?.router.reachable && error);
  return `
    <div class="login-wrap">
      <button class="iconbtn theme-float" id="theme-login" title="Theme">☾</button>
      <div>
        <div class="login">
          <div class="logo">H</div>
          <h1>Home Network</h1>
          <p class="muted">Sign in to continue</p>
          <p class="muted">${unsupported ? "This device is not recognized. Metrics stay Unsupported." : `${esc(snap?.router.model || "Not detected")} · ${esc(snap?.router.url || "")}`}</p>
          ${lock}
          ${error ? `<p class="bad">${esc(error)}</p>` : ""}
          <form id="login-form">
            <label>Username<input name="username" autocomplete="username" value="admin" ${locked ? "disabled" : ""} /></label>
            <label>Password<input name="password" type="password" autocomplete="current-password" ${locked ? "disabled" : ""} /></label>
            <button class="btn primary" type="submit" ${locked ? "disabled" : ""}>Log in</button>
          </form>
          <p class="muted" style="margin:16px 0 0">Home Network Dashboard</p>
        </div>
        <div class="login-extra">
          <button class="btn" id="demo-huawei">Demo Huawei</button>
          <button class="btn" id="demo-openwrt">Demo OpenWrt</button>
          <button class="btn" id="redetect">Detect</button>
        </div>
      </div>
    </div>
  `;
}

function bindLogin() {
  document.querySelector("#login-form")?.addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const form = ev.target as HTMLFormElement;
    const data = new FormData(form);
    try {
      error = "";
      if (!snap?.router.reachable && snap?.provider !== "mock-huawei") {
        await invoke("detect_router", { demo: null });
        await refreshSnap();
      }
      await invoke("login", { username: data.get("username"), password: data.get("password") });
      await afterLogin();
    } catch (e) {
      error = parseErr(e);
      await refreshSnap();
      render();
    }
  });
  document.querySelector("#demo-huawei")?.addEventListener("click", () => startDemo("huawei"));
  document.querySelector("#demo-openwrt")?.addEventListener("click", () => startDemo("openwrt"));
  document.querySelector("#redetect")?.addEventListener("click", async () => {
    try {
      error = "";
      await invoke("detect_router", { demo: null });
    } catch (e) {
      error = parseErr(e);
    }
    await refreshSnap();
    render();
  });
  document.querySelector("#theme-login")?.addEventListener("click", () => {
    const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
    applyTheme(next);
  });
}

async function afterLogin() {
  await refreshSnap();
  await loadDevices();
  await pullSystem();
  page = "overview";
  samples = [];
  window.clearInterval(statusTimer);
  statusTimer = window.setInterval(() => {
    if (!snap?.authenticated) return;
    void liveRefresh();
  }, 2500);
  await pullTraffic();
  await renderPage();
}

async function liveRefresh() {
  await pullTraffic();
  if (page === "overview" || page === "map" || page === "devices") {
    try {
      await loadDevices();
    } catch {
      /* keep last list */
    }
  }
  const wan = document.querySelector("#wan-chip");
  if (wan) wan.textContent = `↓ ${fmtMbps(lastTraffic?.downloadMbps, Boolean(lastTraffic?.warmup))} · ↑ ${fmtMbps(lastTraffic?.uploadMbps, Boolean(lastTraffic?.warmup))}`;
  const cpu = document.querySelector("#cpu-chip");
  if (cpu) cpu.textContent = cpuLabel();
  const ram = document.querySelector("#ram-chip");
  if (ram) ram.textContent = ramLabel();
  const up = document.querySelector("#uptime-chip");
  if (up) up.textContent = uptimeLabel();
  const root = document.querySelector("#page");
  if (!root || paletteOpen || selectedMac) return;
  if (page === "overview") await overview(root);
}

async function startDemo(kind: string) {
  error = "";
  await invoke("detect_router", { demo: kind });
  await invoke("login", { username: "demo", password: "demo" });
  await afterLogin();
}

function pageHead(title: string, lead: string) {
  return `<h1 class="page-title">${title}</h1><p class="page-lead">${lead}</p>`;
}

function cardHead(icon: string, title: string, extra = "") {
  return `<div class="card-head">${icon}<span>${title}</span><span style="margin-left:auto">${extra}</span></div>`;
}

async function overview(root: Element) {
  if (!devices.length) await loadDevices();
  if (!lastSystem) await pullSystem();
  const online = devices.filter((d) => d.online);
  const wifi = devices.filter(isWifi);
  const lan = devices.filter((d) => !isWifi(d));
  const groups = [...new Set(devices.map(groupName))];
  let wirelessHtml = `<p class="warn">Wireless radios: Unsupported on this firmware.</p>`;
  if (cap("wireless") === "available") {
    try {
      const radios = await invoke<{ ssid: string; enabled: boolean; channel?: number | null }[]>("get_wireless");
      wirelessHtml = radios
        .map((r) => `<div class="iface"><i class="dot ${r.enabled ? "on" : "off"}"></i><span>${esc(r.ssid)}</span><b>${r.channel != null ? `Ch ${r.channel}` : ""}</b></div>`)
        .join("") || `<p class="muted">No radios reported.</p>`;
    } catch {
      wirelessHtml = `<p class="warn">Wireless read failed.</p>`;
    }
  }
  root.innerHTML = `
    <p class="page-lead">Live overview of this device. Figures refresh automatically.</p>
    <div class="cards cards-4">
      <div class="card">${cardHead(ICONS.settings, "System")}<div class="metric" style="font-size:22px">${esc(snap?.router.model || snap?.provider || "Gateway")}</div><div class="sub">${esc(snap?.router.version || snap?.provider || "")} · ${esc(snap?.router.url || "")}</div></div>
      <div class="card">${cardHead(ICONS.qos, "CPU")}<div class="metric">${lastSystem?.cpuPercent == null ? "Not reported" : `${lastSystem.cpuPercent}%`}</div><div class="bar"><span style="width:${lastSystem?.cpuPercent ?? 0}%"></span></div><div class="sub">${lastSystem?.cpuPercent == null ? "CPU was not on the status page." : "From the modem status page."}</div></div>
      <div class="card">${cardHead(ICONS.dhcp, "Memory")}<div class="metric">${ramMetric()}</div><div class="bar"><span style="width:${lastSystem?.memoryPercent ?? (lastSystem?.memoryTotalKb ? Math.round(((lastSystem.memoryUsedKb || 0) / lastSystem.memoryTotalKb) * 100) : 0)}%"></span></div><div class="sub">${lastSystem?.memoryPercent == null && lastSystem?.memoryTotalKb == null ? "The modem did not report memory." : "From the modem status page."}</div></div>
      <div class="card">${cardHead(ICONS.overview, "Uptime")}<div class="metric">${fmtUptime(lastSystem?.uptimeSecs)}</div><div class="sub">${lastSystem?.uptimeSecs == null ? "Uptime was not on the status page." : "From the modem status page."}</div></div>
    </div>
    <div class="cards cards-3">
      <div class="card">${cardHead(ICONS.map, "Network Interfaces", `<button class="btn" id="check-inet">Check Internet</button>`)}
        <div class="iface"><i class="dot ${lan.length ? "on" : "off"}"></i><span>lan</span><b>${lan.length} clients</b></div>
        <div class="iface"><i class="dot ${wifi.length ? "on" : "off"}"></i><span>wifi</span><b>${wifi.length} clients</b></div>
        <div class="iface"><i class="dot ${snap?.router.reachable ? "on" : "off"}"></i><span>wan</span><b>${fmtMbps(lastTraffic?.downloadMbps, Boolean(lastTraffic?.warmup))}</b></div>
        <div class="sub">Active connections: Unsupported</div>
      </div>
      <div class="card">${cardHead(ICONS.wireless, "Wireless")}${wirelessHtml}<div class="sub">${groups.join(" · ")}</div></div>
      <div class="card">${cardHead(ICONS.log, "Storage")}<div class="metric" style="font-size:22px">Unsupported</div><div class="sub">Disk and flash usage are not exposed.</div></div>
    </div>
    <div class="card" style="margin-bottom:12px">${cardHead(ICONS.settings, "Updates", `<button class="btn" id="check-upd">Check now</button>`)}
      <div class="iface"><i class="dot on"></i><span>Home Network Dashboard</span><b>${esc(updateBanner || "up to date")}</b></div>
    </div>
    <div class="card" style="margin-bottom:12px">${cardHead(ICONS.map, "Quick Actions")}
      <div class="quick">${navItems().filter((i) => i.show && i.id !== "overview").slice(0, 8).map((i) => `<button data-page="${i.id}">${ICONS[i.id]}${i.label}</button>`).join("")}</div>
    </div>
    <div class="grid-2">
      <div class="card">${cardHead(ICONS.traffic, "Live Throughput")}
        <div class="row" style="justify-content:space-around;margin-bottom:8px">
          <div style="text-align:center"><div class="muted">↓ Download</div><div class="metric">${lastTraffic?.warmup ? "—" : lastTraffic?.downloadMbps?.toFixed(1) ?? "—"}</div><div class="muted">Mbps</div></div>
          <div style="text-align:center"><div class="muted">↑ Upload</div><div class="metric">${lastTraffic?.warmup ? "—" : lastTraffic?.uploadMbps?.toFixed(1) ?? "—"}</div><div class="muted">Mbps</div></div>
        </div>
        ${areaChart()}
        <div class="statline"><span>Peak</span><span>↓ ${peakDown.toFixed(1)} Mbps · ↑ ${peakUp.toFixed(1)} Mbps</span></div>
        <div class="statline"><span>Last 24 h</span><span>Unsupported</span></div>
        <div class="statline"><span>Since adapter start</span><span>↓ ${fmtBytes(lastTraffic?.received)} · ↑ ${fmtBytes(lastTraffic?.sent)}</span></div>
        <div class="sub">${esc(lastTraffic?.kind || "WAN")}. First sample is warmup.</div>
      </div>
      <div class="card">${cardHead(ICONS.devices, "Clients")}
        <div class="clients">${online.slice(0, 12).map((d) => `<div class="client"><i class="dot on"></i><span>${esc(d.name)}</span><span class="sig">${esc(d.ip)} · ${esc(d.portType || "LAN")}</span></div>`).join("") || `<p class="muted">No clients online.</p>`}</div>
        <div class="sub">Wi-Fi signal appears on Devices when the station table answers. Per-device internet traffic: Unsupported</div>
      </div>
    </div>
  `;
  root.querySelectorAll<HTMLButtonElement>("[data-page]").forEach((btn) => {
    btn.onclick = async () => {
      page = btn.dataset.page as Page;
      await renderPage();
    };
  });
  document.querySelector("#check-inet")?.addEventListener("click", async () => {
    try {
      error = "";
      await invoke("check_internet");
    } catch (e) {
      error = parseErr(e);
    }
    await overview(root);
  });
  document.querySelector("#check-upd")?.addEventListener("click", () => openUrl("https://github.com/Long18/home-network-dashboard/releases"));
}

async function mapView(root: Element) {
  await loadDevices();
  const wifi = devices.filter(isWifi);
  const lan = devices.filter((d) => !isWifi(d));
  const groups = [...new Set(devices.map(groupName))].map((name) => ({
    name,
    rows: devices.filter((d) => groupName(d) === name),
  }));
  const tile = (d: Device) => `<button class="device-card" data-open="${esc(d.mac)}">
    <div class="avatar">${KIND_SVG[deviceKind(d)] || KIND_SVG.computer}</div>
    <div><strong>${esc(d.name)}</strong><div class="muted">${esc(d.ip)}</div></div>
    <span class="${d.online ? "ok" : "muted"}">${d.online ? "●" : "○"}</span>
  </button>`;
  root.innerHTML = `
    ${pageHead("Network Map", "Live view of the devices connected to this router. Tap a device to see details or change its icon.")}
    <div class="map-meta"><span>${devices.length} devices · ${wifi.length} Wi-Fi · ${lan.length} wired · Internet ${fmtMbps(lastTraffic?.downloadMbps, Boolean(lastTraffic?.warmup))}</span><span><i class="dot on"></i> active · idle</span></div>
    <div class="map">
      <div class="map-col">
        <div class="node"><div class="glyph">${ICONS.traffic}</div><strong>Internet</strong><div class="muted">${snap?.router.reachable ? "Connected" : "Offline"}</div><div>${fmtMbps(lastTraffic?.downloadMbps, Boolean(lastTraffic?.warmup))}</div></div>
        <div class="node"><div class="sub">Internet data used</div><div class="metric" style="font-size:22px">${fmtBytes((lastTraffic?.received || 0) + (lastTraffic?.sent || 0))}</div><div class="sub">↓ ${fmtBytes(lastTraffic?.received)} · ↑ ${fmtBytes(lastTraffic?.sent)}</div></div>
      </div>
      <div class="map-link"></div>
      <div class="map-col">
        <div class="node"><div class="glyph">${ICONS.map}</div><strong>${esc(snap?.router.model || "Gateway")}</strong><div class="muted">Router</div></div>
      </div>
      <div class="map-link"></div>
      <div class="map-groups">${groups
        .map(
          (g) => `<div class="map-group"><div class="group-head"><div class="avatar">${g.rows[0] && isWifi(g.rows[0]) ? ICONS.wireless : ICONS.devices}</div><div><strong>${esc(g.name)}</strong><div class="muted">${g.rows.length} devices</div></div></div><div class="map-link"></div><div class="tiles">${g.rows.map(tile).join("")}</div></div>`,
        )
        .join("")}</div>
    </div>
  `;
  root.querySelectorAll<HTMLElement>("[data-open]").forEach((el) => {
    el.onclick = () => {
      selectedMac = el.dataset.open || "";
      render();
      void renderPage();
    };
  });
}

async function devicesView(root: Element, blockedOnly: boolean) {
  await loadDevices();
  let filterMode = "";
  let filterEnabled = false;
  if (cap("macFilter") !== "unsupported") {
    try {
      const filter = await invoke<{ enabled: boolean; mode?: string | null }>("get_mac_filter");
      filterMode = filter.mode || "";
      filterEnabled = filter.enabled;
    } catch (e) {
      error = parseErr(e);
    }
  }
  const allowlist = filterMode === "whitelist";
  await pullStations();
  const reserved = await invoke<{ mac: string; ip: string }[]>("get_static_dhcp").catch(() => []);
  const fixed = new Map(reserved.map((r) => [r.mac.toLowerCase(), r.ip]));
  const rows = devices.filter((d) => {
    if (blockedOnly && !d.blocked) return false;
    const q = search.toLowerCase();
    return !q || d.name.toLowerCase().includes(q) || d.mac.includes(q) || d.ip.includes(q);
  });
  root.innerHTML = `
    ${pageHead(blockedOnly ? "Blocked" : "Devices", blockedOnly ? "Devices currently on the MAC denylist." : "Everything on your network. Rename a device, disconnect it, or block its internet when the firmware allows.")}
    <div class="card">
      <div class="row" style="justify-content:space-between"><strong>Connected & known devices</strong><span class="muted">${rows.length} total</span></div>
      ${cap("macFilter") === "unsupported" ? "" : `<p class="muted">MAC filter: ${filterEnabled ? "on" : "off"} · ${allowlist ? "allowlist" : filterMode === "blacklist" ? "denylist" : "unknown"}</p>`}
      ${allowlist ? `<p class="warn">The modem is in allowlist mode. Block and unblock are refused. The app will not switch the modem to denylist.</p>` : ""}
      <div class="row" style="margin:10px 0"><input id="search" placeholder="Search name, MAC, IP" value="${esc(search)}" /></div>
      <div class="table-wrap"><table class="devtable"><thead><tr><th>Device</th><th>Connection</th><th>Fixed IP <span class="help-inline" title="Read from the modem static DHCP table when a reservation exists.">?</span></th><th>Block internet <span class="help-inline" title="Uses the Huawei MAC denylist when available.">?</span></th><th></th></tr></thead>
      <tbody>${rows.map((d) => `<tr>
        <td><div class="row"><div class="avatar">${KIND_SVG[deviceKind(d)] || KIND_SVG.computer}</div><div><strong>${esc(d.name)}</strong>${d.protected ? ' <span class="pill">protected</span>' : ""}<div class="muted">${esc(d.mac)}</div></div></div></td>
        <td><span class="pill">${esc(d.ssid || d.portType || "LAN")}</span><div class="muted">${esc(d.ip)} · ${d.online ? "Online" : "Offline"}${stationFor(d.mac)?.rssi != null ? ` · ${stationFor(d.mac)?.rssi} dBm` : ""}</div></td>
        <td>${fixed.get(d.mac.toLowerCase()) ? esc(fixed.get(d.mac.toLowerCase()) || "") : `<span class="muted">—</span>`}</td>
        <td>${cap("macFilter") === "unsupported" || d.protected || allowlist ? `<span class="muted">${d.blocked ? "Blocked" : "—"}</span>` : `<button class="toggle ${d.blocked ? "on" : ""}" data-block="${esc(d.mac)}" data-on="${d.blocked ? "0" : "1"}" title="${d.blocked ? "Unblock" : "Block internet"}"></button>`}</td>
        <td><div class="row">${cap("kick") === "unsupported" || d.protected ? "" : `<button class="btn" data-kick="${esc(d.mac)}">Disconnect</button>`}<button class="btn" data-open="${esc(d.mac)}">Details</button></div></td>
      </tr>`).join("")}</tbody></table></div>
    </div>
  `;
  document.querySelector("#search")?.addEventListener("input", (ev) => {
    search = (ev.target as HTMLInputElement).value;
    void devicesView(root, blockedOnly);
  });
  root.querySelectorAll<HTMLElement>("[data-open]").forEach((el) => {
    el.onclick = () => {
      selectedMac = el.dataset.open || "";
      render();
      void renderPage();
    };
  });
  root.querySelectorAll<HTMLButtonElement>("[data-kick]").forEach((btn) => {
    btn.onclick = async () => {
      if (!confirmAction("Disconnect this device for a moment? It may reconnect.")) return;
      try {
        await invoke("kick_device", { mac: btn.dataset.kick });
      } catch (e) {
        error = parseErr(e);
      }
      await devicesView(root, blockedOnly);
    };
  });
  root.querySelectorAll<HTMLButtonElement>("[data-block]").forEach((btn) => {
    btn.onclick = async () => {
      const on = btn.dataset.on === "1";
      if (!confirmAction(on ? "Block this MAC from the network?" : "Unblock this MAC?")) return;
      try {
        await invoke("set_block", { mac: btn.dataset.block, block: on });
      } catch (e) {
        error = parseErr(e);
      }
      await devicesView(root, blockedOnly);
    };
  });
}

async function trafficView(root: Element) {
  const draw = async () => {
    await pullTraffic();
    const dest = await invoke<{ capability: Cap; items: { host: string; ip: string; device?: string; proto?: string }[]; message?: string }>("get_destinations");
    const hosts = dest.capability === "available" ? dest.items.length : 0;
    root.innerHTML = `
      ${pageHead("Traffic Map", "Where this gateway's internet traffic is going right now. Country maps stay hidden unless the adapter can geolocate real destinations.")}
      <div class="cards cards-4">
        <div class="card"><div class="card-head">DOWNLOAD</div><div class="metric">${fmtMbps(lastTraffic?.downloadMbps, Boolean(lastTraffic?.warmup))}</div></div>
        <div class="card"><div class="card-head">UPLOAD</div><div class="metric">${fmtMbps(lastTraffic?.uploadMbps, Boolean(lastTraffic?.warmup))}</div></div>
        <div class="card"><div class="card-head">COUNTRIES</div><div class="metric">Unsupported</div><div class="sub">No geolocation lookup is performed.</div></div>
        <div class="card"><div class="card-head">CONNECTIONS</div><div class="metric">${dest.capability === "available" ? String(hosts) : "Unsupported"}</div></div>
      </div>
      <div class="card" style="margin-bottom:12px">${areaChart()}</div>
      <div class="card">
        <div class="row"><strong>Destinations</strong><span class="pill">${dest.capability}</span></div>
        ${
          dest.capability !== "available"
            ? `<p class="warn">${esc(dest.message || "Unsupported")}</p>`
            : `<table><thead><tr><th>Host</th><th>IP</th><th>Client</th><th>Proto</th></tr></thead><tbody>
                ${dest.items.map((i) => `<tr><td>${esc(i.host)}</td><td>${esc(i.ip)}</td><td>${esc(i.device || "")}</td><td>${esc(i.proto || "")}</td></tr>`).join("")}
              </tbody></table>`
        }
      </div>
    `;
  };
  await draw();
  window.clearInterval(trafficTimer);
  trafficTimer = window.setInterval(() => {
    if (page === "traffic") void draw();
  }, 2500);
}

async function qosView(root: Element) {
  if (cap("qosDscp") === "unsupported") {
    root.innerHTML = `${pageHead("QoS", "OpenWrt SQM is shown only when the router reports it. This is not a fake Mbps limit.")}<div class="card"><p>QoS SQM: ${cap("qosSqm") === "available" ? "available" : "Unsupported"}</p></div>`;
    return;
  }
  await loadDevices();
  const qos = await invoke<{ enabled: boolean; rules: { name: string; sourceIp: string; destIp: string; dscp: string }[]; deviceRateLimit: boolean }>("get_qos");
  root.innerHTML = `
    ${pageHead("QoS", "Huawei can mark DSCP on traffic. That is not Smart Queue and does not guarantee Mbps.")}
    <div class="card">
      <div class="row" style="justify-content:space-between"><strong>Turn on classification</strong><span class="pill">${qos.enabled ? "on" : "off"}</span></div>
      <p class="muted">Per-device Mbps limit: ${qos.deviceRateLimit ? "available" : "Unsupported"}. DSCP 46 is voice, DSCP 34 is video.</p>
      ${devices.map((d) => `<div class="row" style="justify-content:space-between;padding:10px 0;border-bottom:1px solid var(--line)"><div><strong>${esc(d.name)}</strong><div class="muted">${esc(d.ip)}</div></div><div class="row">
        <button class="btn" data-qos="${esc(d.mac)}" data-dscp="46">DSCP 46</button>
        <button class="btn" data-qos="${esc(d.mac)}" data-dscp="34">DSCP 34</button>
        <button class="btn" data-qos-off="${esc(d.mac)}">Clear session rule</button>
      </div></div>`).join("")}
    </div>
  `;
  root.querySelectorAll<HTMLButtonElement>("[data-qos]").forEach((btn) => {
    btn.onclick = async () => {
      if (!confirmAction("Write a DSCP rule for this device's current IP? DHCP may change the IP.")) return;
      await invoke("set_qos", { mac: btn.dataset.qos, dscp: Number(btn.dataset.dscp), enabled: true });
      await qosView(root);
    };
  });
  root.querySelectorAll<HTMLButtonElement>("[data-qos-off]").forEach((btn) => {
    btn.onclick = async () => {
      if (!confirmAction("Delete the QoS rule created in this session?")) return;
      await invoke("set_qos", { mac: btn.dataset.qosOff, dscp: 46, enabled: false });
      await qosView(root);
    };
  });
}

async function dhcpView(root: Element) {
  if (cap("dhcp") !== "available") {
    root.innerHTML = `${pageHead("DHCP & DNS", "This router does not expose that data.")}<div class="card"><p class="warn">Unsupported</p></div>`;
    return;
  }
  const leases = await invoke<Record<string, unknown>[]>("get_dhcp");
  const pools = await invoke<Record<string, unknown>[]>("get_dhcp_pools").catch(() => []);
  const reserved = await invoke<Record<string, unknown>[]>("get_static_dhcp").catch(() => []);
  const table = (rows: Record<string, unknown>[], keys: string[]) =>
    rows.length
      ? `<table class="devtable"><thead><tr>${keys.map((k) => `<th>${k}</th>`).join("")}</tr></thead><tbody>${rows
          .map((r) => `<tr>${keys.map((k) => `<td>${esc(String(r[k] ?? ""))}</td>`).join("")}</tr>`)
          .join("")}</tbody></table>`
      : `<p class="muted">No entries.</p>`;
  root.innerHTML = `${pageHead("DHCP & DNS", "Clients currently on the network. Address pools and fixed reservations are listed separately.")}
    <div class="card"><strong>Clients</strong>${table(leases, ["hostname", "ip", "mac"])}</div>
    <div class="card" style="margin-top:12px"><strong>Address pools</strong>${table(pools, ["hostname", "ip"])}</div>
    <div class="card" style="margin-top:12px"><strong>Fixed reservations</strong>${table(reserved, ["hostname", "ip", "mac"])}</div>`;
}

async function wirelessView(root: Element) {
  if (cap("wireless") !== "available") {
    root.innerHTML = `${pageHead("Wireless", "This router does not expose that data.")}<div class="card"><p class="warn">Unsupported</p></div>`;
    return;
  }
  const radios = await invoke<Record<string, unknown>[]>("get_wireless");
  await pullStations();
  root.innerHTML = `${pageHead("Wireless", "SSIDs, channels, and associated station signal when the modem exposes them. Passwords are never shown.")}
    <div class="card">${
      radios.length
        ? `<table class="devtable"><thead><tr><th>id</th><th>ssid</th><th>enabled</th><th>channel</th></tr></thead><tbody>${radios
            .map((r) => `<tr><td>${esc(String(r.id ?? ""))}</td><td>${esc(String(r.ssid ?? ""))}</td><td>${esc(String(r.enabled ?? ""))}</td><td>${esc(String(r.channel ?? ""))}</td></tr>`)
            .join("")}</tbody></table>`
        : `<p class="muted">No entries.</p>`
    }</div>
    <div class="card" style="margin-top:12px"><div class="card-head">STATIONS</div>${
      lastStations.length
        ? `<table class="devtable"><thead><tr><th>MAC</th><th>Signal</th><th>Link rate</th></tr></thead><tbody>${lastStations
            .map((s) => `<tr><td>${esc(s.mac)}</td><td>${s.rssi == null ? "Not reported" : `${s.rssi} dBm`}</td><td>${s.txRate == null ? "Not reported" : `TX ${s.txRate} · RX ${s.rxRate ?? "—"} Mbit/s`}</td></tr>`)
            .join("")}</tbody></table>`
        : `<p class="muted">No associated stations reported.</p>`
    }<div class="sub">Link rate is the Wi-Fi PHY rate, not internet traffic.</div></div>`;
}

async function guestView(root: Element) {
  const guest = await invoke<{ ssid: string; enabled: boolean }>("get_guest");
  root.innerHTML = `${pageHead("Guest Network", "Guest SSID read from the modem. This app does not change the guest password.")}
    <div class="card"><div class="row" style="justify-content:space-between"><div><strong>${esc(guest.ssid)}</strong><div class="muted">Guest Wi-Fi</div></div><span class="pill">${guest.enabled ? "on" : "off"}</span></div></div>`;
}

async function wanView(root: Element) {
  await pullTraffic();
  const wan = await invoke<{ ip?: string | null; gateway?: string | null; connected: boolean; dns?: string | null; ddns?: string | null; ntp?: string | null }>("get_wan");
  root.innerHTML = `${pageHead("Internet (WAN)", "Internet WAN address, gateway, DNS, DDNS, and NTP when the router exposes them. Throughput comes from WAN counters.")}
    <div class="cards cards-3">
      <div class="card"><div class="card-head">STATUS</div><div class="metric" style="font-size:22px">${wan.connected ? "Connected" : "Unknown"}</div></div>
      <div class="card"><div class="card-head">WAN IP</div><div class="metric" style="font-size:22px">${esc(wan.ip || "Not reported")}</div></div>
      <div class="card"><div class="card-head">GATEWAY</div><div class="metric" style="font-size:22px">${esc(wan.gateway || "Not reported")}</div></div>
    </div>
    <div class="card" style="margin-bottom:12px"><div class="card-head">THROUGHPUT</div><div class="metric" style="font-size:22px">↓ ${fmtMbps(lastTraffic?.downloadMbps, Boolean(lastTraffic?.warmup))}</div><div class="sub">↑ ${fmtMbps(lastTraffic?.uploadMbps, Boolean(lastTraffic?.warmup))}</div></div>
    <div class="cards cards-3">
      <div class="card"><div class="card-head">DNS</div><div class="metric" style="font-size:18px">${esc(wan.dns || "Not reported")}</div></div>
      <div class="card"><div class="card-head">DDNS</div><div class="metric" style="font-size:18px">${esc(wan.ddns || "Not reported")}</div></div>
      <div class="card"><div class="card-head">NTP</div><div class="metric" style="font-size:18px">${esc(wan.ntp || "Not reported")}</div></div>
    </div>
    <div class="card">${areaChart()}</div>`;
}

async function meshView(root: Element) {
  root.innerHTML = `${pageHead("Mesh Wi-Fi", "The modem exposes an EasyMesh topology page. This app reads that the page exists and does not invent node names or signal.")}
    <div class="card"><div class="row" style="justify-content:space-between"><strong>EasyMesh</strong><span class="pill">${cap("mesh") === "available" ? "page available" : "Unsupported"}</span></div><p class="muted">Agent names and backhaul rates stay Not reported until the topology table can be parsed.</p></div>`;
}

async function statusView(root: Element) {
  await pullSystem();
  const optic = snap?.provider === "huawei" || snap?.provider === "mock-huawei"
    ? await invoke<{ link: string; txPower: string; rxPower: string; temperature: string }>("get_optic").catch(() => null)
    : null;
  const ports = await invoke<{ port: number; link: string; speed: string; duplex: string }[]>("get_eth_ports").catch(() => []);
  root.innerHTML = `${pageHead("Status", "Modem health read from the status and optical pages.")}
    <div class="cards cards-4">
      <div class="card"><div class="card-head">CPU</div><div class="metric">${lastSystem?.cpuPercent == null ? "Not reported" : `${lastSystem.cpuPercent}%`}</div></div>
      <div class="card"><div class="card-head">UPTIME</div><div class="metric" style="font-size:22px">${fmtUptime(lastSystem?.uptimeSecs)}</div></div>
      <div class="card"><div class="card-head">MEMORY</div><div class="metric">${ramMetric()}</div><div class="sub">${lastSystem?.memoryPercent == null && lastSystem?.memoryTotalKb == null ? "The modem did not report memory." : "From the modem status page."}</div></div>
      <div class="card"><div class="card-head">OPTICAL</div><div class="metric" style="font-size:22px">${optic ? esc(optic.link) : "Not reported"}</div><div class="sub">${optic ? `RX ${esc(optic.rxPower)} · TX ${esc(optic.txPower)} · ${esc(optic.temperature)}` : "No optical page on this router."}</div></div>
    </div>
    <div class="card" style="margin-top:12px"><div class="card-head">ETHERNET PORTS</div>${
      ports.length
        ? `<table class="devtable"><thead><tr><th>Port</th><th>Link</th><th>Speed</th><th>Duplex</th></tr></thead><tbody>${ports
            .map((p) => `<tr><td>LAN${p.port}</td><td>${esc(p.link)}</td><td>${esc(p.speed)}</td><td>${esc(p.duplex)}</td></tr>`)
            .join("")}</tbody></table>`
        : `<p class="muted">Ethernet ports: Not reported</p>`
    }</div>`;
}

async function parentalView(root: Element) {
  if (cap("parental") !== "available") {
    root.innerHTML = `${pageHead("Parental", "This router does not expose parental control.")}<div class="card"><p class="warn">Unsupported</p></div>`;
    return;
  }
  const state = await invoke<{ enabled: boolean }>("get_parental");
  root.innerHTML = `${pageHead("Parental", "Read-only status from the modem. This app does not change parental rules.")}
    <div class="card"><div class="row" style="justify-content:space-between"><strong>Parental control</strong><span class="pill">${state.enabled ? "on" : "off"}</span></div></div>`;
}

async function firewallView(root: Element) {
  const rules = cap("firewall") === "available" ? await invoke<Record<string, unknown>[]>("get_firewall") : [];
  const forwards = cap("portForward") === "available" ? await invoke<Record<string, unknown>[]>("get_port_forwards") : [];
  const dmz = snap?.provider === "huawei" || snap?.provider === "mock-huawei" ? await invoke<string | null>("get_dmz").catch(() => null) : null;
  root.innerHTML = `
    ${pageHead("Firewall", "Firewall level, DMZ, and port forwards appear only when the router exposes them.")}
    <div class="card"><strong>Firewall</strong>
      ${
        cap("firewall") !== "available"
          ? `<p class="warn">Unsupported</p>`
          : `<table class="devtable"><thead><tr><th>Name</th><th>Level / target</th><th>State</th></tr></thead><tbody>${rules
              .map((r) => `<tr><td>${esc(String(r.name ?? ""))}</td><td>${esc(String(r.target ?? ""))}</td><td>${r.enabled ? "on" : "off"}</td></tr>`)
              .join("")}</tbody></table>`
      }
    </div>
    <div class="card" style="margin-top:12px"><strong>DMZ</strong>
      <p class="muted">${dmz ? esc(dmz) : "No DMZ host reported."}</p>
    </div>
    <div class="card" style="margin-top:12px"><strong>Port forward</strong>
      ${
        cap("portForward") !== "available"
          ? `<p class="warn">Unsupported</p>`
          : forwards.length
            ? `<table class="devtable"><thead><tr><th>Name</th><th>Proto</th><th>Port</th><th>Destination</th></tr></thead><tbody>${forwards
                .map((r) => `<tr><td>${esc(String(r.name ?? ""))}</td><td>${esc(String(r.proto ?? ""))}</td><td>${esc(String(r.srcDport ?? ""))}</td><td>${esc(String(r.destIp ?? ""))}:${esc(String(r.destPort ?? ""))}</td></tr>`)
                .join("")}</tbody></table>`
            : `<p class="muted">No port forwards.</p>`
      }
    </div>
  `;
}

async function logView(root: Element) {
  const rows = (await invoke<{ at: string; action: string; target: string; ok: boolean; detail: string }[]>("get_log")).slice(0, 12);
  const sys = cap("systemLog") === "available" ? await invoke<string[]>("get_system_log") : [];
  root.innerHTML = `
    ${pageHead("System Log", "App actions and router logs when the firmware exposes them.")}
    <div class="card"><strong>App log</strong>
      <table><tbody>${rows.map((r) => `<tr><td>${esc(fmtWhen(r.at))}</td><td>${esc(r.action)}</td><td>${esc(r.target)}</td><td>${r.ok ? "ok" : "fail"}</td><td>${esc(r.detail)}</td></tr>`).join("")}</tbody></table>
    </div>
    <div class="card" style="margin-top:12px"><strong>System log</strong>
      ${cap("systemLog") === "available" ? `<pre>${esc(sys.join("\n"))}</pre>` : `<p class="warn">Unsupported on this firmware.</p>`}
    </div>
  `;
}

async function settingsView(root: Element) {
  const update = await invoke<{ current: string; latest?: string; newer: boolean; htmlUrl?: string; notes?: string }>("check_update").catch((e) => {
    error = parseErr(e);
    return null;
  });
  root.innerHTML = `
    ${pageHead("Settings", "LAN address, provider, appearance, updates, and protected MACs.")}
    <div class="card" style="display:grid;gap:10px">
      <label>Modem or router address<input id="url" value="${esc(snap?.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap?.router.url || "https://192.168.1.1")}" /></label>
      <p class="muted">Only http/https to a LAN IP or localhost.</p>
      <label>Provider
        <select id="provider">
          <option value="auto">Auto detect</option>
          <option value="huawei">Huawei</option>
          <option value="openwrt">OpenWrt</option>
        </select>
      </label>
      <label>Appearance
        <select id="theme">
          <option value="auto">Auto</option>
          <option value="light">Light</option>
          <option value="dark">Dark</option>
        </select>
      </label>
      <button class="btn primary" id="save">Save</button>
    </div>
    <div class="card" style="margin-top:12px">
      <strong>Updates</strong>
      <p>Running ${esc(update?.current || "this build")}. ${update ? (update.newer ? `Version ${esc(update.latest || "")} is available.` : esc(update.notes || "No newer release.")) : "GitHub Releases could not be checked."}</p>
      <button class="btn" id="open-rel">Open GitHub Releases</button>
    </div>
    <div class="card" style="margin-top:12px">
      <strong>This computer</strong>
      <p class="muted">${esc((snap?.localMacs || []).join(", ") || "MAC unread")}</p>
      <p>Protection uses the MAC and IP of the machine running the app, plus a local list.</p>
      <p>Extra protected MACs: ${esc((snap?.protected || []).filter((mac) => !(snap?.localMacs || []).includes(mac)).join(", ") || "none")}</p>
      <div class="row">
        <input id="protect-mac" placeholder="MAC to protect" />
        <button class="btn" id="protect-add">Add</button>
      </div>
    </div>
  `;
  (document.querySelector("#theme") as HTMLSelectElement).value = snap?.theme || "auto";
  const providerGuess =
    snap?.provider === "huawei" || snap?.provider === "mock-huawei"
      ? "huawei"
      : snap?.provider === "openwrt" || snap?.provider === "mock-openwrt"
        ? "openwrt"
        : "auto";
  (document.querySelector("#provider") as HTMLSelectElement).value = providerGuess;
  document.querySelector("#save")?.addEventListener("click", async () => {
    try {
      error = "";
      await invoke("save_settings", {
        routerUrl: (document.querySelector("#url") as HTMLInputElement).value,
        provider: (document.querySelector("#provider") as HTMLSelectElement).value,
        theme: (document.querySelector("#theme") as HTMLSelectElement).value,
      });
      await refreshSnap();
      render();
      await settingsView(root);
    } catch (e) {
      error = parseErr(e);
      await settingsView(root);
    }
  });
  document.querySelector("#protect-add")?.addEventListener("click", async () => {
    const mac = (document.querySelector("#protect-mac") as HTMLInputElement).value;
    try {
      error = "";
      await invoke("set_protected", { mac, on: true });
      await refreshSnap();
    } catch (e) {
      error = parseErr(e);
    }
    await settingsView(root);
  });
  document.querySelector("#open-rel")?.addEventListener("click", () => openUrl("https://github.com/Long18/home-network-dashboard/releases"));
}

window.addEventListener("keydown", (ev) => {
  if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === "k") {
    ev.preventDefault();
    if (!snap?.authenticated) return;
    paletteOpen = !paletteOpen;
    render();
    void renderPage();
  }
  if (ev.key === "Escape" && (paletteOpen || selectedMac)) {
    paletteOpen = false;
    selectedMac = "";
    render();
    void renderPage();
  }
});

void boot();
