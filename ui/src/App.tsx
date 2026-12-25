import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { GooeyToaster, gooeyToast } from "goey-toast";
import { useEffect, useMemo, useState } from "react";
import { t, type Lang } from "./i18n";

type Page =
  | "overview" | "map" | "devices" | "traffic" | "blocked"
  | "parental" | "guest" | "wireless" | "wan" | "dhcp"
  | "firewall" | "qos" | "status" | "mesh" | "log" | "settings";
type Cap = "available" | "unsupported" | "unknown";
type Copy = ReturnType<typeof t>;
type Kind = "computer" | "phone" | "tv" | "tablet" | "camera" | "printer" | "console" | "nas";

interface Snapshot {
  authenticated: boolean;
  username?: string | null;
  provider: string;
  demo: boolean;
  router: { reachable: boolean; provider: string; model?: string | null; version?: string | null; url: string };
  lock?: { lockLeft: number; lockAfter: number; loginTimes?: number } | null;
  capabilities: Record<string, Cap>;
  theme: string;
  language: Lang;
  sessionExpired: boolean;
}
interface Device {
  ip: string; mac: string; name: string; hostname: string; portType: string; deviceType?: string;
  ssid?: string | null; online: boolean; blocked: boolean; protected: boolean;
}
interface Traffic { warmup: boolean; uploadMbps: number | null; downloadMbps: number | null; sent?: number; received?: number }
interface Station { mac: string; rssi?: number | null; txRate?: number | null; rxRate?: number | null; snr?: number | null; mode?: string | null }
interface System {
  cpuPercent?: number | null; memoryPercent?: number | null; uptimeSecs?: number | null;
  hardwareVersion?: string | null; softwareVersion?: string | null; vendor?: string | null;
  releaseTime?: string | null; serial?: string | null; ontId?: string | null; ontStatus?: string | null; ponMode?: string | null;
}

const GENERAL: Page[] = ["overview", "map", "devices", "traffic", "blocked", "parental", "guest"];
const ADVANCED: Page[] = ["wireless", "wan", "dhcp", "firewall", "qos", "status", "mesh", "log", "settings"];
const KINDS: Kind[] = ["computer", "phone", "tv", "tablet", "camera", "printer", "console", "nas"];

function errText(e: unknown) {
  const raw = String(e);
  try { return JSON.parse(raw).message || raw; } catch { return raw; }
}
function applyTheme(theme: string) {
  const dark = theme === "dark" || (theme === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}
function capOk(snap: Snapshot, key: string) {
  return snap.capabilities[key] !== "unsupported";
}
function isWifi(d: Device) {
  return d.portType.toLowerCase().includes("wifi") || Boolean(d.ssid);
}
function groupName(d: Device, copy: Copy) {
  return d.ssid || (isWifi(d) ? copy.wifiClients : copy.wired);
}
function fmtUptime(secs?: number | null) {
  if (secs == null) return "—";
  const d = Math.floor(secs / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  const m = Math.floor((secs % 3600) / 60);
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m`;
}
function fmtBytes(n?: number | null) {
  if (n == null) return "—";
  if (n < 1024) return `${n} B`;
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MB`;
  return `${(n / 1024 ** 3).toFixed(2)} GB`;
}
function fmtMbps(v?: number | null, warmup?: boolean) {
  if (warmup) return "…";
  return v == null ? "—" : `${v.toFixed(1)} Mbps`;
}
function deviceKind(d: Device): Kind {
  const saved = localStorage.getItem(`hnd-icon-${d.mac}`) as Kind | null;
  if (saved && KINDS.includes(saved)) return saved;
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

function Icon({ d }: { d: string }) {
  return <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8"><path d={d} /></svg>;
}
const ICONS: Record<Page, string> = {
  overview: "M12 8v4l3 2M12 4a8 8 0 100 16 8 8 0 000-16z",
  map: "M12 5a2 2 0 100-4 2 2 0 000 4zM5 21a2 2 0 100-4 2 2 0 000 4zM19 21a2 2 0 100-4 2 2 0 000 4zM12 7v4M12 11H5v6M12 11h7v6",
  devices: "M4 5h16v11H4V5zm4 14h8",
  traffic: "M12 4a8 8 0 100 16 8 8 0 000-16zM3 12h18",
  blocked: "M12 4a8 8 0 100 16 8 8 0 000-16zM7 7l10 10",
  parental: "M9 11a3 3 0 100-6 3 3 0 000 6zm7-1a2.4 2.4 0 100-4.8A2.4 2.4 0 0016 10zM4 19c.6-3 2.6-5 5-5s4.4 2 5 5",
  guest: "M5 11a10 10 0 0114 0M8 14a6 6 0 018 0M12 18h.01",
  wireless: "M5 10a10 10 0 0114 0M8 13a6 6 0 018 0M12 17h.01",
  wan: "M12 4a8 8 0 100 16 8 8 0 000-16zM3 12h18M12 4a12 12 0 010 16",
  dhcp: "M4 6h16v12H4V6zm4 4h8M8 14h5",
  firewall: "M12 3l8 4v5c0 5-3.5 8-8 9-4.5-1-8-4-8-9V7l8-4z",
  qos: "M4 18V9M10 18V5M16 18v-7M20 18H3",
  status: "M4 16l4-5 3 3 5-7 4 5",
  mesh: "M6 12a2 2 0 100-4 2 2 0 000 4zM18 9a2 2 0 100-4 2 2 0 000 4zM18 19a2 2 0 100-4 2 2 0 000 4zM8 12h6",
  log: "M7 4h10v16H7zM10 8h4M10 12h4M10 16h3",
  settings: "M12 15a3 3 0 100-6 3 3 0 000 6zM12 3v2M12 19v2M4.9 6.3l1.4 1.4M17.7 16.3l1.4 1.4",
};
const KIND_PATH: Record<Kind, string> = {
  computer: "M3 5h18v12H3V5zm5 14h8",
  phone: "M8 3h8v18H8V3z",
  tv: "M3 6h18v12H3V6zm5 14h8",
  tablet: "M6 3h12v18H6V3z",
  camera: "M4 8h4l2-2h4l2 2h4v11H4V8zm8 8a3 3 0 100-6 3 3 0 000 6z",
  printer: "M7 8V4h10v4M6 17H4V9h16v8h-2M7 14h10v6H7v-6z",
  console: "M3 8h18v9H3V8zm5 4h3M9.5 10.5v3",
  nas: "M5 3h14v18H5V3zm3 5h8M8 12h8M8 16h5",
};

function Chart({ samples, copy }: { samples: { down: number; up: number }[]; copy?: Copy }) {
  const w = 560, h = 168;
  if (!samples.length) return <p className="muted">—</p>;
  const rows = samples.length === 1 ? [samples[0], samples[0]] : samples;
  const max = Math.max(1, ...rows.flatMap((s) => [s.down, s.up]));
  const pts = (key: "down" | "up") =>
    rows.map((s, i) => `${(i / (rows.length - 1)) * w},${h - (s[key] / max) * (h - 16) - 8}`);
  const area = (key: "down" | "up", color: string) => {
    const line = pts(key);
    return <><polygon fill={color} fillOpacity=".18" points={`0,${h} ${line.join(" ")} ${w},${h}`} /><polyline fill="none" stroke={color} strokeWidth="2" points={line.join(" ")} /></>;
  };
  return (
    <>
      {copy ? <div className="row muted"><span><i className="dot on" /> {copy.download}</span><span><i className="dot" style={{ background: "var(--up)" }} /> {copy.upload}</span><span>{copy.peak} {max.toFixed(1)} Mbps</span></div> : null}
      <svg className="chart" viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" role="img">
        {area("down", "var(--down)")}
        {area("up", "var(--up)")}
      </svg>
    </>
  );
}

function downsample(points: { down: number; up: number }[], n = 180) {
  if (points.length <= n) return points;
  const size = Math.ceil(points.length / n);
  const out: { down: number; up: number }[] = [];
  for (let i = 0; i < points.length; i += size) {
    const chunk = points.slice(i, i + size);
    out.push({
      down: chunk.reduce((s, p) => s + p.down, 0) / chunk.length,
      up: chunk.reduce((s, p) => s + p.up, 0) / chunk.length,
    });
  }
  return out;
}

export function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [page, setPage] = useState<Page>("overview");
  const [menu, setMenu] = useState(false);
  const [collapsed, setCollapsed] = useState(localStorage.getItem("hnd-rail") === "1");
  const [palette, setPalette] = useState(false);
  const [help, setHelp] = useState(false);
  const [query, setQuery] = useState("");
  const [devices, setDevices] = useState<Device[]>([]);
  const [samples, setSamples] = useState<{ down: number; up: number }[]>([]);
  const [traffic, setTraffic] = useState<Traffic | null>(null);
  const [system, setSystem] = useState<System | null>(null);
  const [selected, setSelected] = useState<string>("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  const [confirm, setConfirm] = useState<{ title: string; run: () => Promise<void> } | null>(null);
  const lang: Lang = snap?.language === "en" ? "en" : "vi";
  const copy = t(lang);

  async function refresh() {
    const next = await invoke<Snapshot>("get_snapshot");
    setSnap(next);
    applyTheme(next.theme || "auto");
    document.documentElement.lang = next.language === "en" ? "en" : "vi";
    if (next.sessionExpired) gooeyToast.warning(copy.sessionExpired);
    setDevices(next.authenticated ? await invoke<Device[]>("list_devices") : []);
    if (next.authenticated) {
      setSystem(await invoke<System>("get_system").catch(() => null));
    }
  }

  useEffect(() => {
    void (async () => {
      try {
        await invoke("detect_router", { demo: null });
        await invoke("restore_session").catch(() => undefined);
        await refresh();
      } catch (e) {
        setError(errText(e));
        await refresh().catch(() => undefined);
      } finally {
        setBusy(false);
      }
    })();
  }, []);

  useEffect(() => {
    if (!snap?.authenticated) return;
    const id = window.setInterval(() => {
      void invoke<Traffic>("get_traffic").then((row) => {
        setTraffic(row);
        if (row.warmup) return;
        setSamples((prev) => [...prev.slice(-47), { down: row.downloadMbps ?? 0, up: row.uploadMbps ?? 0 }]);
      }).catch(() => undefined);
      void refresh().catch(() => undefined);
    }, 4000);
    void invoke<Traffic>("get_traffic").then(setTraffic).catch(() => undefined);
    void invoke<{ points: { downloadMbps?: number | null; uploadMbps?: number | null; gap: boolean }[] }>("get_history", { hours: 1 }).then((h) => {
      const pts = h.points.filter((p) => !p.gap).map((p) => ({ down: p.downloadMbps ?? 0, up: p.uploadMbps ?? 0 }));
      if (pts.length) setSamples((prev) => (prev.length ? prev : pts.slice(-48)));
    }).catch(() => undefined);
    return () => window.clearInterval(id);
  }, [snap?.authenticated]);

  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === "k") {
        ev.preventDefault();
        setPalette((v) => !v);
      }
      if (ev.key === "Escape") { setPalette(false); setConfirm(null); setMenu(false); setHelp(false); setSelected(""); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const labels = useMemo(() => ({
    overview: copy.overview, map: copy.map, devices: copy.devices, traffic: copy.traffic, blocked: copy.blocked,
    parental: copy.parental, guest: copy.guest, wireless: copy.wireless, wan: copy.wan, dhcp: copy.dhcp,
    firewall: copy.firewall, qos: copy.qos, status: copy.status, mesh: copy.mesh, log: copy.log, settings: copy.settings,
  }), [copy]);

  const visible = (id: Page) => {
    if (!snap) return true;
    if (id === "blocked") return capOk(snap, "macFilter");
    if (id === "parental") return snap.capabilities.parental === "available" || snap.demo;
    if (id === "guest") return snap.capabilities.guest !== "unsupported";
    if (id === "wireless") return snap.provider === "openwrt" || snap.capabilities.wireless !== "unsupported";
    if (id === "dhcp") return snap.provider === "openwrt" || snap.capabilities.dhcp !== "unsupported";
    if (id === "firewall") return snap.capabilities.firewall !== "unsupported" || snap.capabilities.portForward !== "unsupported";
    if (id === "mesh") return snap.capabilities.mesh === "available" || snap.demo;
    if (id === "qos") return snap.capabilities.qosDscp !== "unsupported" || snap.provider === "openwrt";
    return true;
  };

  if (busy) return <div className="main"><div className="skel" /><div className="skel" /></div>;
  if (!snap?.authenticated) return <Login copy={copy} snap={snap} error={error} onDone={refresh} setError={setError} />;

  const navBtn = (id: Page) => visible(id) ? (
    <button key={id} className={page === id ? "active" : ""} onClick={() => { setPage(id); setMenu(false); }}>
      <Icon d={ICONS[id]} /><span className="nav-label">{labels[id]}</span>
    </button>
  ) : null;

  const toggleTheme = () => {
    const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
    applyTheme(next);
    void invoke("save_settings", { routerUrl: snap.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap.router.url, provider: "auto", theme: next }).then(refresh);
  };

  return (
    <>
      <GooeyToaster theme={document.documentElement.dataset.theme === "dark" ? "dark" : "light"} />
      <div className={`shell ${collapsed ? "collapsed" : ""}`}>
        <aside className={`sidebar ${menu ? "open" : ""}`}>
          <div className="brand"><div className="logo">H</div><div><strong>{copy.app}</strong><span>{snap.demo ? "Demo" : snap.router.model || snap.provider}</span></div></div>
          <nav className="nav">
            <div className="nav-group">{copy.general}</div>
            {GENERAL.map(navBtn)}
            <div className="nav-group">{copy.advanced}</div>
            {ADVANCED.map(navBtn)}
          </nav>
          <div className="side-foot"><button onClick={() => void invoke("logout").then(refresh)}><Icon d="M10 7V5h10v14H10v-2M4 12h10" /><span className="nav-label">{copy.logout}</span></button></div>
        </aside>
        <div className="workspace">
          <header className="topbar">
            <button className="btn iconbtn rail" title={copy.collapse} onClick={() => { const next = !collapsed; setCollapsed(next); localStorage.setItem("hnd-rail", next ? "1" : "0"); }}>{collapsed ? "›" : "‹"}</button>
            <button className="btn iconbtn menu-btn" onClick={() => setMenu((v) => !v)}>☰</button>
            <div className="grow"><h2>{labels[page]}</h2></div>
            <button className="chip searchchip" onClick={() => setPalette(true)}>{copy.search} ⌘K</button>
            <span className="chip"><i className={`dot ${snap.router.reachable ? "on" : "off"}`} />{snap.router.reachable ? copy.onlineNow : copy.offline}</span>
            <span className="chip hide-sm">CPU {system?.cpuPercent == null ? "—" : `${system.cpuPercent}%`}</span>
            <span className="chip hide-sm">RAM {system?.memoryPercent == null ? "—" : `${system.memoryPercent}%`}</span>
            <span className="chip">↓ {fmtMbps(traffic?.downloadMbps, traffic?.warmup)} · ↑ {fmtMbps(traffic?.uploadMbps, traffic?.warmup)}</span>
            <span className="chip hide-sm">{fmtUptime(system?.uptimeSecs)}</span>
            <button className="btn iconbtn" onClick={toggleTheme}>{document.documentElement.dataset.theme === "dark" ? "☀" : "☾"}</button>
            <button className="btn iconbtn" onClick={() => setHelp(true)}>?</button>
          </header>
          <main className="main">
            {error ? <p className="bad">{error}</p> : null}
            <PageBody page={page} copy={copy} snap={snap} devices={devices} samples={samples} traffic={traffic} system={system} setDevices={setDevices} setConfirm={setConfirm} refresh={refresh} setPage={setPage} setSelected={setSelected} />
          </main>
        </div>
        <nav className="bottom">
          {(["overview", "devices", "traffic", "settings"] as Page[]).map((id) => (
            <button key={id} className={page === id ? "active" : ""} onClick={() => setPage(id)}>{labels[id]}</button>
          ))}
        </nav>
        {palette ? (
          <div className="dialog-back" onClick={() => setPalette(false)}>
            <div className="card palette" onClick={(e) => e.stopPropagation()}>
              <input autoFocus value={query} onChange={(e) => setQuery(e.target.value)} placeholder={copy.search} />
              {[...GENERAL, ...ADVANCED].filter((id) => visible(id) && labels[id].toLowerCase().includes(query.toLowerCase())).map((id) => (
                <button key={id} className="btn" onClick={() => { setPage(id); setPalette(false); }}>{labels[id]}</button>
              ))}
            </div>
          </div>
        ) : null}
        {help ? (
          <div className="dialog-back" onClick={() => setHelp(false)}>
            <div className="card dialog" onClick={(e) => e.stopPropagation()}>
              <strong>{copy.help}</strong>
              <p className="muted">{copy.helpBody}</p>
              <button className="btn" onClick={() => setHelp(false)}>{copy.cancel}</button>
            </div>
          </div>
        ) : null}
        {selected ? <DeviceDialog copy={copy} device={devices.find((d) => d.mac === selected)} setSelected={setSelected} refresh={refresh} setDevices={setDevices} /> : null}
        {confirm ? (
          <div className="dialog-back">
            <div className="card dialog">
              <p>{confirm.title}</p>
              <div className="row">
                <button className="btn" onClick={() => setConfirm(null)}>{copy.cancel}</button>
                <button className="btn primary" onClick={() => void confirm.run().finally(() => setConfirm(null))}>{copy.confirm}</button>
              </div>
            </div>
          </div>
        ) : null}
      </div>
    </>
  );
}

function Login({ copy, snap, error, onDone, setError }: { copy: Copy; snap: Snapshot | null; error: string; onDone: () => Promise<void>; setError: (v: string) => void }) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const left = snap?.lock ? Math.max(0, (snap.lock.lockAfter || 3) - (snap.lock.loginTimes || 0)) : null;
  useEffect(() => {
    void invoke<string | null>("saved_username").then((name) => { if (name) setUsername(name); }).catch(() => undefined);
    void invoke("restore_session").then(() => onDone()).catch(() => undefined);
  }, []);
  async function enter(demo: string | null) {
    try {
      setError("");
      await invoke("detect_router", { demo });
      await invoke("login", { username: demo ? "demo" : username, password: demo ? "demo" : password });
      setPassword("");
      await onDone();
    } catch (e) { setError(errText(e)); }
  }
  return (
    <div className="login-wrap">
      <div className="card login">
        <div className="logo">H</div>
        <h1>{copy.app}</h1>
        <p className="muted">{snap?.router.model || snap?.router.provider || "—"} · {snap?.router.url || ""}</p>
        {snap?.lock?.lockLeft ? <p className="bad">{snap.lock.lockLeft}s</p> : null}
        {left != null && (snap?.lock?.loginTimes || 0) > 0 ? <p className="warn">{left} {copy.attempts}</p> : null}
        {error ? <p className="bad">{error}</p> : null}
        <form className="login" onSubmit={(e) => { e.preventDefault(); void enter(null); }}>
          <label>{copy.username}<input value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" /></label>
          <label>{copy.password}<input type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" /></label>
          <button className="btn primary" type="submit">{copy.login}</button>
        </form>
        <div className="row">
          <button className="btn" type="button" onClick={() => void enter("huawei")}>{copy.demoHuawei}</button>
          <button className="btn" type="button" onClick={() => void enter("openwrt")}>{copy.demoOpenwrt}</button>
          <button className="btn" type="button" onClick={() => void invoke("detect_router", { demo: null }).then(onDone).catch((e) => setError(errText(e)))}>{copy.detect}</button>
        </div>
      </div>
    </div>
  );
}

function Head({ title, lead }: { title: string; lead: string }) {
  return <><h1 className="page-title">{title}</h1><p className="page-lead">{lead}</p></>;
}

function useLoad<T>(cmd: string) {
  const [data, setData] = useState<T | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    void invoke<T>(cmd).then(setData).catch((e) => setErr(errText(e)));
  }, [cmd]);
  return { data, err };
}

function PageBody(props: {
  page: Page; copy: Copy; snap: Snapshot; devices: Device[]; samples: { down: number; up: number }[];
  traffic: Traffic | null; system: System | null;
  setDevices: (d: Device[]) => void; setConfirm: (c: { title: string; run: () => Promise<void> } | null) => void;
  refresh: () => Promise<void>; setPage: (p: Page) => void; setSelected: (mac: string) => void;
}) {
  const { page } = props;
  if (page === "overview") return <Overview {...props} />;
  if (page === "map") return <MapView {...props} />;
  if (page === "devices" || page === "blocked") return <Devices {...props} blockedOnly={page === "blocked"} />;
  if (page === "traffic") return <TrafficPage {...props} />;
  if (page === "wireless") return <Wifi copy={props.copy} />;
  if (page === "guest") return <Guest copy={props.copy} />;
  if (page === "wan") return <Wan copy={props.copy} samples={props.samples} traffic={props.traffic} />;
  if (page === "dhcp") return <Dhcp copy={props.copy} />;
  if (page === "firewall") return <Firewall copy={props.copy} />;
  if (page === "qos") return <Qos {...props} />;
  if (page === "status") return <Status copy={props.copy} system={props.system} />;
  if (page === "mesh") return <Mesh copy={props.copy} />;
  if (page === "parental") return <Parental copy={props.copy} />;
  if (page === "log") return <LogView copy={props.copy} />;
  return <Settings copy={props.copy} snap={props.snap} refresh={props.refresh} />;
}

function Overview({ copy, snap, devices, samples, traffic, system, setPage }: {
  copy: Copy; snap: Snapshot; devices: Device[]; samples: { down: number; up: number }[]; traffic: Traffic | null; system: System | null; setPage: (p: Page) => void;
}) {
  const wan = useLoad<{ connected: boolean; ip?: string | null }>("get_wan");
  const optic = useLoad<{ rxPower: string; link: string }>("get_optic");
  const alerts = useLoad<{ message: string; severity: string }[]>("get_alerts");
  const events = useLoad<{ at: string; message: string }[]>("get_events");
  const radios = useLoad<{ ssid: string; enabled: boolean; channel?: number | null }[]>("get_wireless");
  const online = devices.filter((d) => d.online);
  const wifi = devices.filter(isWifi);
  const lan = devices.filter((d) => !isWifi(d));
  const peak = samples.reduce((m, s) => ({ down: Math.max(m.down, s.down), up: Math.max(m.up, s.up) }), { down: 0, up: 0 });
  const seen = new Set<string>();
  const recent = (events.data || []).filter((e) => { const k = `${e.at}-${e.message}`; if (seen.has(k)) return false; seen.add(k); return true; }).slice(0, 6);
  return (
    <>
      <Head title={copy.overview} lead={copy.leadOverview} />
      <div className="cards-4">
        <div className="card"><div className="card-head">{copy.system}</div><div className="metric" style={{ fontSize: 22 }}>{snap.router.model || snap.provider}</div><div className="sub">{system?.softwareVersion || snap.router.version || snap.provider}</div></div>
        <Metric label="CPU" value={system?.cpuPercent == null ? "—" : `${system.cpuPercent}%`} pct={system?.cpuPercent} />
        <Metric label="RAM" value={system?.memoryPercent == null ? "—" : `${system.memoryPercent}%`} pct={system?.memoryPercent} />
        <Metric label={copy.uptime} value={fmtUptime(system?.uptimeSecs)} />
      </div>
      <div className="cards-3">
        <div className="card">
          <div className="card-head"><span>{copy.interfaces}</span><span style={{ marginLeft: "auto" }}><DiagnoseButton copy={copy} /></span></div>
          <div className="iface"><span><i className={`dot ${lan.length ? "on" : "off"}`} /> LAN</span><b>{lan.length}</b></div>
          <div className="iface"><span><i className={`dot ${wifi.length ? "on" : "off"}`} /> Wi-Fi</span><b>{wifi.length}</b></div>
          <div className="iface"><span><i className={`dot ${wan.data?.connected ? "on" : "off"}`} /> WAN</span><b>{wan.data?.ip || wan.err || "—"}</b></div>
          <div className="iface"><span>{copy.optic}</span><b>{optic.data ? `${optic.data.rxPower} dBm` : "—"}</b></div>
        </div>
        <div className="card">
          <div className="card-head">{copy.wireless}</div>
          {(radios.data || []).map((r) => <div className="iface" key={r.ssid}><span><i className={`dot ${r.enabled ? "on" : "off"}`} /> {r.ssid}</span><b>{r.channel != null ? `CH ${r.channel}` : ""}</b></div>)}
          {!radios.data?.length ? <p className="muted">{radios.err || copy.unread}</p> : null}
        </div>
      </div>
      <div className="grid-2">
        <div className="card">
          <div className="card-head">{copy.live}</div>
          <div className="row" style={{ justifyContent: "space-around" }}>
            <div><div className="muted">{copy.download}</div><div className="metric">{fmtMbps(traffic?.downloadMbps, traffic?.warmup)}</div></div>
            <div><div className="muted">{copy.upload}</div><div className="metric">{fmtMbps(traffic?.uploadMbps, traffic?.warmup)}</div></div>
          </div>
          <Chart samples={samples} copy={copy} />
          <div className="statline"><span>{copy.peak}</span><span>↓ {peak.down.toFixed(1)} · ↑ {peak.up.toFixed(1)} Mbps</span></div>
          <div className="statline"><span>{copy.bytes}</span><span>↓ {fmtBytes(traffic?.received)} · ↑ {fmtBytes(traffic?.sent)}</span></div>
        </div>
        <div className="card">
          <div className="card-head">{copy.clients}</div>
          {online.slice(0, 10).map((d) => <div className="client" key={d.mac}><span><i className="dot on" /> {d.name || d.hostname}</span><span className="muted">{d.ip}</span></div>)}
          <p className="muted">{copy.perDeviceWhy}</p>
        </div>
      </div>
      <div className="grid-2">
        <div className="card"><div className="card-head">{copy.attention}</div>{(alerts.data || []).length ? alerts.data!.map((a) => <p key={a.message} className={a.severity === "bad" ? "bad" : "warn"}>{a.message}</p>) : <p className="muted">{copy.empty}</p>}</div>
        <div className="card"><div className="card-head">{copy.recent}</div>{recent.map((e, i) => <p key={`${e.at}-${i}`}>{e.message}</p>)}</div>
      </div>
      <div className="row">
        {(["map", "devices", "wireless", "wan", "status"] as Page[]).map((id) => <button key={id} className="chip" onClick={() => setPage(id)}>{copy[id]}</button>)}
      </div>
    </>
  );
}

function Metric({ label, value, pct }: { label: string; value: string; pct?: number | null }) {
  return <div className="card"><div className="muted">{label}</div><div className="metric">{value}</div>{pct != null ? <div className="bar"><span style={{ width: `${pct}%` }} /></div> : null}</div>;
}

function DiagnoseButton({ copy }: { copy: Copy }) {
  const [report, setReport] = useState<{ steps: { id: string; ok: boolean; detail: string }[] } | null>(null);
  return (
    <div>
      <button className="btn" onClick={() => void invoke<typeof report>("diagnose_network").then(setReport)}>{copy.check}</button>
      {report?.steps.map((s) => <p key={s.id} className={s.ok ? "ok" : "bad"}>{s.detail}</p>)}
    </div>
  );
}

function MapView({ copy, snap, devices, traffic, setSelected }: { copy: Copy; snap: Snapshot; devices: Device[]; traffic: Traffic | null; setSelected: (mac: string) => void }) {
  const wifi = devices.filter(isWifi);
  const lan = devices.filter((d) => !isWifi(d));
  const groups = [...new Set(devices.map((d) => groupName(d, copy)))].map((name) => ({ name, rows: devices.filter((d) => groupName(d, copy) === name) }));
  return (
    <>
      <Head title={copy.map} lead={copy.leadMap} />
      <p className="muted">{devices.length} · Wi-Fi {wifi.length} · {copy.wired} {lan.length} · {fmtMbps(traffic?.downloadMbps, traffic?.warmup)}</p>
      <div className="map">
        <div className="card node"><div><strong>Internet</strong><div className="muted">{snap.router.reachable ? copy.onlineNow : copy.offline}</div><div>{fmtMbps(traffic?.downloadMbps, traffic?.warmup)}</div><div className="sub">{fmtBytes((traffic?.received || 0) + (traffic?.sent || 0))}</div></div></div>
        <div className="map-link" />
        <div className="card node"><div><strong>{snap.router.model || "ONT"}</strong><div className="muted">Router</div></div></div>
        <div className="map-link" />
        <div className="map-groups">{groups.map((g) => (
          <div key={g.name}>
            <div className="muted">{g.name} · {g.rows.length}</div>
            <div className="tiles">{g.rows.map((d) => (
              <button className="device-card" key={d.mac} onClick={() => setSelected(d.mac)}>
                <span className="avatar"><Icon d={KIND_PATH[deviceKind(d)]} /></span>
                <span><strong>{d.name || d.hostname || d.ip}</strong><div className="muted">{d.ip}</div></span>
                <span className={d.online ? "ok" : "muted"}>{d.online ? "●" : "○"}</span>
              </button>
            ))}</div>
          </div>
        ))}</div>
      </div>
    </>
  );
}

function Devices({ copy, devices, setConfirm, refresh, setDevices, setSelected, blockedOnly }: {
  copy: Copy; devices: Device[]; blockedOnly: boolean;
  setConfirm: (c: { title: string; run: () => Promise<void> } | null) => void;
  refresh: () => Promise<void>; setDevices: (d: Device[]) => void; setSelected: (mac: string) => void;
}) {
  const [q, setQ] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [scope, setScope] = useState<"all" | "online" | "offline">(blockedOnly ? "all" : "online");
  const stations = useLoad<Station[]>("get_stations");
  const reserved = useLoad<{ ip: string; mac: string }[]>("get_static_dhcp");
  const filter = useLoad<{ enabled: boolean; mode?: string | null }>("get_mac_filter");
  const shown = devices.filter((d) => `${d.name} ${d.hostname} ${d.ip} ${d.mac}`.toLowerCase().includes(q.toLowerCase()) && (!blockedOnly || d.blocked) && (scope === "all" || d.online === (scope === "online")));
  const selectable = shown.filter((d) => !d.protected);
  const chosen = selectable.filter((d) => picked.includes(d.mac));
  const allOn = selectable.length > 0 && chosen.length === selectable.length;
  const sig = (mac: string) => stations.data?.find((s) => s.mac.toLowerCase() === mac.toLowerCase());
  const fixed = (mac: string) => reserved.data?.find((r) => r.mac.toLowerCase() === mac.toLowerCase())?.ip;
  const allowlist = filter.data?.mode === "whitelist";
  async function reload() { await refresh(); setDevices(await invoke("list_devices")); setPicked([]); }
  function toggle(mac: string) { setPicked((prev) => prev.includes(mac) ? prev.filter((m) => m !== mac) : [...prev, mac]); }
  function askMany(title: string, rows: Device[], runOne: (d: Device) => Promise<unknown>) {
    setConfirm({ title, run: async () => {
      let failed = 0;
      for (const d of rows) { try { await runOne(d); } catch { failed += 1; } }
      await reload();
      if (failed) gooeyToast.error(`${title} (${failed})`);
      else gooeyToast.success(copy.confirm);
    } });
  }
  const toBlock = chosen.filter((d) => !d.blocked);
  const toUnblock = chosen.filter((d) => d.blocked);
  return (
    <>
      <Head title={blockedOnly ? copy.blocked : copy.devices} lead={blockedOnly ? copy.leadBlocked : copy.leadDevices} />
      <section className="card">
        {filter.data ? <p className="muted">MAC {filter.data.enabled ? "on" : "off"} · {filter.data.mode || "—"}</p> : null}
        {allowlist ? <p className="warn">{copy.allowlist}</p> : null}
        <div className="row">
          {([["online", copy.filterOnline], ["offline", copy.filterOffline], ["all", copy.filterAll]] as const).map(([id, label]) => (
            <button key={id} className={`chip ${scope === id ? "active" : ""}`} onClick={() => setScope(id)}>{label}</button>
          ))}
        </div>
        <div className="row">
          <label className="row"><input className="check" type="checkbox" checked={allOn} onChange={() => setPicked(allOn ? [] : selectable.map((d) => d.mac))} /> {copy.selectAll}</label>
          <span className="muted">{copy.selectedN} {chosen.length}</span>
          <button className="btn" disabled={!toBlock.length || allowlist} onClick={() => askMany(`${copy.block} ${toBlock.length}?`, toBlock, (d) => invoke("set_block", { mac: d.mac, block: true }))}>{copy.block}</button>
          <button className="btn" disabled={!toUnblock.length || allowlist} onClick={() => askMany(`${copy.unblock} ${toUnblock.length}?`, toUnblock, (d) => invoke("set_block", { mac: d.mac, block: false }))}>{copy.unblock}</button>
          <button className="btn" disabled={!chosen.length || blockedOnly} onClick={() => askMany(`${copy.kick} ${chosen.length}?`, chosen, (d) => invoke("kick_device", { mac: d.mac }))}>{copy.kick}</button>
        </div>
        <input value={q} onChange={(e) => setQ(e.target.value)} placeholder={copy.search} />
        <table className="table">
          <thead><tr><th></th><th>{copy.devices}</th><th>{copy.connection}</th><th>{copy.reservedIp}</th><th>{copy.signal}</th><th></th></tr></thead>
          <tbody>
            {shown.map((d) => (
              <tr key={d.mac}>
                <td><input className="check" type="checkbox" disabled={d.protected} checked={picked.includes(d.mac)} onChange={() => toggle(d.mac)} aria-label={d.name || d.mac} /></td>
                <td><div className="row"><span className="avatar"><Icon d={KIND_PATH[deviceKind(d)]} /></span><div><strong>{d.name || d.hostname}</strong>{d.protected ? <span className="pill">{copy.protected}</span> : null}<div className="muted">{d.mac}</div></div></div></td>
                <td><span className="pill">{d.ssid || d.portType || "LAN"}</span><div className="muted">{d.ip} · {d.online ? copy.onlineNow : copy.offline}</div></td>
                <td>{fixed(d.mac) || "—"}</td>
                <td>{sig(d.mac)?.rssi != null ? `${sig(d.mac)?.rssi} dBm` : "—"}</td>
                <td className="row">
                  <button className="btn" disabled={d.protected || allowlist} onClick={() => setConfirm({ title: `${d.blocked ? copy.unblock : copy.block} ${d.name || d.mac}?`, run: async () => { await invoke("set_block", { mac: d.mac, block: !d.blocked }); gooeyToast.success(copy.confirm); await reload(); } })}>{d.blocked ? copy.unblock : copy.block}</button>
                  <button className="btn" disabled={d.protected} onClick={() => setConfirm({ title: `${copy.kick} ${d.name || d.mac}?`, run: async () => { await invoke("kick_device", { mac: d.mac }); gooeyToast.success(copy.kick); } })}>{copy.kick}</button>
                  <button className="btn" onClick={() => setSelected(d.mac)}>{copy.details}</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <div className="cards-mobile">{shown.map((d) => (
          <div className="card" key={d.mac}>
            <div className="row">
              <input className="check" type="checkbox" disabled={d.protected} checked={picked.includes(d.mac)} onChange={() => toggle(d.mac)} aria-label={d.name || d.mac} />
              <button className="btn" onClick={() => setSelected(d.mac)}><strong>{d.name || d.hostname}</strong></button>
            </div>
            <p>{d.ip}</p>
          </div>
        ))}</div>
        {!shown.length ? <p className="muted">{copy.empty}</p> : null}
      </section>
    </>
  );
}

function DeviceDialog({ copy, device, setSelected, refresh, setDevices }: {
  copy: Copy; device?: Device; setSelected: (v: string) => void;
  refresh: () => Promise<void>; setDevices: (d: Device[]) => void;
}) {
  const stations = useLoad<Station[]>("get_stations");
  const [name, setName] = useState(device?.name || "");
  if (!device) return null;
  const sta = stations.data?.find((s) => s.mac.toLowerCase() === device.mac.toLowerCase());
  const kind = deviceKind(device);
  return (
    <div className="dialog-back" onClick={() => setSelected("")}>
      <div className="card dialog" onClick={(e) => e.stopPropagation()}>
        <div className="row"><span className="avatar"><Icon d={KIND_PATH[kind]} /></span><div><strong>{device.name || device.hostname}</strong><div className="muted">{device.online ? copy.onlineNow : copy.offline}</div></div></div>
        <div className="kv">
          <span>{copy.connection}</span><div>{device.ssid || device.portType || "LAN"}</div>
          <span>IPv4</span><div>{device.ip}</div>
          <span>MAC</span><div>{device.mac}</div>
          <span>{copy.signal}</span><div>{sta?.rssi == null ? "—" : `${sta.rssi} dBm`}</div>
          <span>PHY</span><div>{sta?.txRate == null ? "—" : `TX ${sta.txRate} · RX ${sta.rxRate ?? "—"}`}</div>
          <span>{copy.traffic}</span><div>{copy.unsupported}</div>
        </div>
        <label>{copy.rename}<input value={name} onChange={(e) => setName(e.target.value)} /></label>
        <div className="row">{KINDS.map((id) => <button key={id} className={`btn ${kind === id ? "primary" : ""}`} onClick={() => { localStorage.setItem(`hnd-icon-${device.mac}`, id); setSelected(device.mac); }}><Icon d={KIND_PATH[id]} /></button>)}</div>
        <div className="row">
          <button className="btn" onClick={() => setSelected("")}>{copy.cancel}</button>
          <button className="btn primary" onClick={() => void invoke("set_nickname", { mac: device.mac, name }).then(async () => { await refresh(); setDevices(await invoke("list_devices")); setSelected(""); })}>{copy.save}</button>
        </div>
      </div>
    </div>
  );
}

function TrafficPage({ copy, samples, traffic }: { copy: Copy; samples: { down: number; up: number }[]; traffic: Traffic | null }) {
  const [hours, setHours] = useState(24);
  const [history, setHistory] = useState<{ points: { at: number; downloadMbps?: number | null; uploadMbps?: number | null; gap: boolean }[]; note?: string | null; ssid?: { name: string; points: { at: number; downloadMbps?: number | null; uploadMbps?: number | null; gap: boolean }[] }[]; lan?: { name: string; points: { at: number; downloadMbps?: number | null; uploadMbps?: number | null; gap: boolean }[] }[] } | null>(null);
  const [ssidPick, setSsidPick] = useState("");
  const [lanPick, setLanPick] = useState("");
  const [ssid, setSsid] = useState<{ ssid: string; downloadMbps?: number | null; uploadMbps?: number | null; sent?: number; received?: number }[] | string>([]);
  const [dest, setDest] = useState("");
  useEffect(() => {
    let stop = false;
    const load = () => {
      void invoke<typeof history>("get_history", { hours }).then((h) => { if (!stop) setHistory(h); }).catch(() => undefined);
      void invoke<Exclude<typeof ssid, string>>("get_ssid_traffic").then((rows) => { if (!stop) setSsid(rows); }).catch((e) => { if (!stop) setSsid(errText(e)); });
      void invoke<{ message?: string | null; capability: string }>("get_destinations").then((d) => { if (!stop) setDest(d.message || d.capability); }).catch((e) => { if (!stop) setDest(errText(e)); });
    };
    load();
    const id = window.setInterval(load, 4000);
    return () => { stop = true; window.clearInterval(id); };
  }, [hours]);
  const trend = (history?.points || []).filter((p) => !p.gap);
  const chart = downsample(trend.map((p) => ({ down: p.downloadMbps ?? 0, up: p.uploadMbps ?? 0 })));
  const avg = (key: "downloadMbps" | "uploadMbps") => trend.length ? trend.reduce((s, p) => s + (p[key] ?? 0), 0) / trend.length : 0;
  const peak = (key: "downloadMbps" | "uploadMbps") => trend.reduce((m, p) => Math.max(m, p[key] ?? 0), 0);
  const stamp = (at?: number) => at ? new Date(at * 1000).toLocaleString() : "—";
  return (
    <>
      <Head title={copy.traffic} lead={copy.leadTraffic} />
      <section className="card">
        <div className="row" style={{ justifyContent: "space-around" }}>
          <div><div className="muted">{copy.download}</div><div className="metric">{fmtMbps(traffic?.downloadMbps, traffic?.warmup)}</div></div>
          <div><div className="muted">{copy.upload}</div><div className="metric">{fmtMbps(traffic?.uploadMbps, traffic?.warmup)}</div></div>
        </div>
        <Chart samples={samples} copy={copy} />
        <div className="statline"><span>{copy.bytes}</span><span>↓ {fmtBytes(traffic?.received)} · ↑ {fmtBytes(traffic?.sent)}</span></div>
      </section>
      <section className="card">
        <strong>{copy.trend}</strong>
        <div className="row">{([[24, copy.hours24], [168, copy.days7], [720, copy.days30]] as const).map(([h, label]) => <button key={h} className={`chip ${hours === h ? "active" : ""}`} onClick={() => setHours(h)}>{label}</button>)}</div>
        {trend.length ? (
          <>
            <div className="statline"><span>{copy.now}</span><span>↓ {fmtMbps(trend[trend.length - 1].downloadMbps)} · ↑ {fmtMbps(trend[trend.length - 1].uploadMbps)}</span></div>
            <div className="statline"><span>{copy.avg}</span><span>↓ {avg("downloadMbps").toFixed(1)} · ↑ {avg("uploadMbps").toFixed(1)} Mbps</span></div>
            <div className="statline"><span>{copy.peak}</span><span>↓ {peak("downloadMbps").toFixed(1)} · ↑ {peak("uploadMbps").toFixed(1)} Mbps</span></div>
            <p className="muted">{stamp(trend[0].at)} → {stamp(trend[trend.length - 1].at)}</p>
            {history?.points.some((p) => p.gap) ? <p className="warn">{copy.gap}</p> : null}
            <Chart samples={chart} copy={copy} />
            <p className="muted">{copy.noHistory}</p>
            <p className="muted">{copy.keepRunning}</p>
          </>
        ) : <p className="muted">{history?.note || copy.noHistory}</p>}
      </section>
      <LinkTrend copy={copy} title={copy.ssidTrend} why={copy.ssidWhy} rows={history?.ssid || []} pick={ssidPick} setPick={setSsidPick} />
      <LinkTrend copy={copy} title={copy.lanTrend} why={copy.lanWhy} rows={history?.lan || []} pick={lanPick} setPick={setLanPick} />
      <section className="card">
        <strong>SSID</strong>
        {typeof ssid === "string" ? <p className="warn">{ssid}</p> : ssid.map((row) => <p key={row.ssid}>{row.ssid}: {row.downloadMbps?.toFixed(2) ?? "—"} / {row.uploadMbps?.toFixed(2) ?? "—"} Mbps · ↓ {fmtBytes(row.received)} · ↑ {fmtBytes(row.sent)}</p>)}
        <p className="muted">{copy.perDeviceWhy}</p>
      </section>
      <section className="card"><strong>{copy.destinations}</strong><p className="muted">{dest || copy.destWhy}</p></section>
    </>
  );
}

function LinkTrend({ copy, title, why, rows, pick, setPick }: {
  copy: Copy; title: string; why: string;
  rows: { name: string; points: { at: number; downloadMbps?: number | null; uploadMbps?: number | null; gap: boolean }[] }[];
  pick: string; setPick: (name: string) => void;
}) {
  const current = rows.find((row) => row.name === pick) || rows[0];
  const trend = (current?.points || []).filter((p) => !p.gap);
  const chart = downsample(trend.map((p) => ({ down: p.downloadMbps ?? 0, up: p.uploadMbps ?? 0 })));
  return (
    <section className="card">
      <strong>{title}</strong>
      <div className="row">{rows.map((row) => <button key={row.name} className={`chip ${(current?.name || "") === row.name ? "active" : ""}`} onClick={() => setPick(row.name)}>{row.name}</button>)}</div>
      {trend.length ? <Chart samples={chart} copy={copy} /> : <p className="muted">{copy.noHistory}</p>}
      <p className="muted">{why}</p>
    </section>
  );
}

function Wifi({ copy }: { copy: Copy }) {
  const radios = useLoad<{ ssid: string; channel?: number | null; enabled: boolean; encryption?: string | null }[]>("get_wireless");
  const stations = useLoad<Station[]>("get_stations");
  if (radios.err) return <p className="warn">{copy.unsupported}: {radios.err}</p>;
  if (!radios.data) return <div className="skel" />;
  return (
    <>
      <Head title={copy.wireless} lead={copy.leadWifi} />
      <div className="cards-3">{radios.data.map((r) => <div className="card" key={r.ssid}><strong>{r.ssid}</strong><p>CH {r.channel ?? "—"} · {r.encryption || "—"} · {r.enabled ? "on" : "off"}</p></div>)}</div>
      <section className="card">
        <table className="table"><thead><tr><th>MAC</th><th>{copy.signal}</th><th>SNR</th><th>PHY</th></tr></thead>
          <tbody>{(stations.data || []).map((s) => <tr key={s.mac}><td>{s.mac}</td><td>{s.rssi ?? "—"} dBm</td><td>{s.snr ?? "—"}</td><td>{s.mode || "—"} · {s.rxRate ?? "—"}/{s.txRate ?? "—"}</td></tr>)}</tbody>
        </table>
      </section>
    </>
  );
}

function Guest({ copy }: { copy: Copy }) {
  const guest = useLoad<{ ssid: string; enabled: boolean }>("get_guest");
  return <><Head title={copy.guest} lead={copy.leadGuest} /><section className="card"><p>{guest.data ? `${guest.data.ssid} · ${guest.data.enabled ? "on" : "off"}` : guest.err || copy.unread}</p><p className="muted">{copy.writesOff}</p></section></>;
}

function Wan({ copy, samples, traffic }: { copy: Copy; samples: { down: number; up: number }[]; traffic: Traffic | null }) {
  const wan = useLoad<{ ip?: string | null; dns?: string | null; gateway?: string | null; connected: boolean; mode?: string | null; vlan?: number | null; mtu?: number | null; uptimeSecs?: number | null; ipv6?: string | null; ipv6Dns?: string | null; ddns?: string | null; ntp?: string | null }>("get_wan");
  const optic = useLoad<{ link: string; rxPower: string; txPower: string; temperature: string; voltage?: string | null; bias?: string | null }>("get_optic");
  return (
    <>
      <Head title={copy.wan} lead={copy.leadWan} />
      <div className="grid-2">
        <section className="card">
          {wan.err ? <p className="bad">{wan.err}</p> : null}
          <div className="kv">
            <span>WAN</span><div>{wan.data?.connected ? copy.onlineNow : copy.unread} · {wan.data?.ip || "—"}</div>
            <span>DNS</span><div>{wan.data?.dns || "—"}</div>
            <span>GW</span><div>{wan.data?.gateway || "—"}</div>
            <span>{copy.mode}</span><div>{wan.data?.mode || "—"}</div>
            <span>{copy.vlan}</span><div>{wan.data?.vlan ?? "—"}</div>
            <span>{copy.mtu}</span><div>{wan.data?.mtu ?? "—"}</div>
            <span>{copy.uptime}</span><div>{fmtUptime(wan.data?.uptimeSecs)}</div>
            <span>{copy.ipv6}</span><div>{wan.data?.ipv6 || "—"}</div>
            <span>{copy.ipv6dns}</span><div>{wan.data?.ipv6Dns || "—"}</div>
            <span>DDNS</span><div>{wan.data?.ddns || "—"}</div>
            <span>NTP</span><div>{wan.data?.ntp || "—"}</div>
          </div>
        </section>
        <section className="card">
          <div className="kv">
            <span>{copy.optic}</span><div>{optic.data?.link || "—"}</div>
            <span>RX</span><div>{optic.data?.rxPower || "—"} dBm</div>
            <span>TX</span><div>{optic.data?.txPower || "—"} dBm</div>
            <span>{copy.temperature}</span><div>{optic.data?.temperature || "—"}</div>
            <span>{copy.voltage}</span><div>{optic.data?.voltage || "—"}</div>
            <span>{copy.bias}</span><div>{optic.data?.bias || "—"}</div>
          </div>
          <Chart samples={samples} copy={copy} />
          <p className="muted">{fmtMbps(traffic?.downloadMbps, traffic?.warmup)}</p>
        </section>
      </div>
    </>
  );
}

function Dhcp({ copy }: { copy: Copy }) {
  const clients = useLoad<{ ip: string; hostname: string; mac: string }[]>("get_dhcp");
  const pools = useLoad<{ ip: string }[]>("get_dhcp_pools");
  const reserved = useLoad<{ ip: string; mac: string; hostname: string }[]>("get_static_dhcp");
  return (
    <>
      <Head title={copy.dhcp} lead={copy.leadDhcp} />
      <div className="cards-3">
        <section className="card"><strong>{copy.dhcpClients}</strong>{(clients.data || []).map((d) => <p key={d.mac + d.ip}>{d.hostname || d.mac} · {d.ip}</p>)}</section>
        <section className="card"><strong>{copy.pools}</strong>{(pools.data || []).map((d) => <p key={d.ip}>{d.ip}</p>)}</section>
        <section className="card"><strong>{copy.reserved}</strong>{(reserved.data || []).length ? reserved.data!.map((d) => <p key={d.mac}>{d.hostname || d.mac} · {d.ip}</p>) : <p className="muted">{copy.empty}</p>}</section>
      </div>
    </>
  );
}

function Firewall({ copy }: { copy: Copy }) {
  const fw = useLoad<{ name: string; target: string }[]>("get_firewall");
  const ports = useLoad<{ name: string; destIp: string; proto?: string; srcDport?: string }[]>("get_port_forwards");
  const dmz = useLoad<string | null>("get_dmz");
  const alg = useLoad<{ name: string; enabled: boolean }[]>("get_alg");
  return (
    <>
      <Head title={copy.firewall} lead={copy.leadFw} />
      <div className="grid-2">
        <section className="card"><div className="kv"><span>{copy.firewall}</span><div>{(fw.data || []).map((r) => r.target || r.name).join(", ") || fw.err || copy.unread}</div><span>DMZ</span><div>{dmz.data || copy.empty}</div></div></section>
        <section className="card"><strong>{copy.alg}</strong>{(alg.data || []).map((a) => <p key={a.name}>{a.name} · {a.enabled ? "on" : "off"}</p>)}</section>
      </div>
      <section className="card"><strong>Port forward</strong>{(ports.data || []).length ? ports.data!.map((p) => <p key={p.name}>{p.name} · {p.proto || ""} {p.srcDport || ""} → {p.destIp}</p>) : <p className="muted">{copy.empty}</p>}</section>
    </>
  );
}

function Qos({ copy, devices, setConfirm, refresh }: { copy: Copy; devices: Device[]; setConfirm: (c: { title: string; run: () => Promise<void> } | null) => void; refresh: () => Promise<void> }) {
  const qos = useLoad<{ enabled?: boolean; managedMacs: string[]; rules?: { name: string; sourceIp: string; dscp: string }[] }>("get_qos");
  return (
    <>
      <Head title={copy.qos} lead={copy.leadQos} />
      <section className="card">
        <p>{qos.data ? `${qos.data.enabled ? "on" : "off"} · ${qos.data.managedMacs.join(", ") || copy.empty}` : qos.err || copy.unsupported}</p>
        {(qos.data?.rules || []).map((r) => <p key={r.name + r.sourceIp}>{r.name} · {r.sourceIp} · DSCP {r.dscp}</p>)}
        <div className="row">{devices.filter((d) => d.online).slice(0, 8).map((d) => (
          <button key={d.mac} className="btn" disabled={d.protected} onClick={() => setConfirm({ title: `DSCP ${d.name || d.mac}?`, run: async () => { await invoke("set_qos", { mac: d.mac, dscp: 46, enabled: true }); gooeyToast.success(copy.qos); await refresh(); } })}>QoS {d.name || d.mac}</button>
        ))}</div>
      </section>
    </>
  );
}

function Status({ copy, system }: { copy: Copy; system: System | null }) {
  const ports = useLoad<{ port: number; link: string; speed: string; rxErrors?: number | null; txErrors?: number | null; rxBytes?: number | null; txBytes?: number | null }[]>("get_eth_ports");
  const optic = useLoad<{ link: string; rxPower: string; txPower: string; temperature: string }>("get_optic");
  return (
    <>
      <Head title={copy.status} lead={copy.leadStatus} />
      <div className="grid-2">
        <section className="card">
          <div className="kv">
            <span>CPU</span><div>{system?.cpuPercent ?? "—"}%</div>
            <span>RAM</span><div>{system?.memoryPercent ?? "—"}%</div>
            <span>{copy.uptime}</span><div>{fmtUptime(system?.uptimeSecs)}</div>
            <span>{copy.hardware}</span><div>{system?.hardwareVersion || "—"}</div>
            <span>{copy.software}</span><div>{system?.softwareVersion || "—"}</div>
            <span>{copy.vendor}</span><div>{system?.vendor || "—"}</div>
            <span>{copy.ont}</span><div>{[system?.ponMode, system?.ontStatus, system?.ontId].filter(Boolean).join(" · ") || "—"}</div>
            <span>{copy.serial}</span><div>{system?.serial || "—"}</div>
          </div>
        </section>
        <section className="card">
          <p>{copy.optic}: {optic.data ? `${optic.data.link} RX ${optic.data.rxPower} TX ${optic.data.txPower}` : copy.unread}</p>
          {(ports.data || []).map((p) => <p key={p.port}>LAN{p.port} {p.link} {p.speed} · {copy.errors} {p.rxErrors ?? "—"}/{p.txErrors ?? "—"} · ↓ {fmtBytes(p.rxBytes)} · ↑ {fmtBytes(p.txBytes)}</p>)}
          <DiagnoseButton copy={copy} />
        </section>
      </div>
    </>
  );
}

function Mesh({ copy }: { copy: Copy }) {
  const mesh = useLoad<{ enabled: boolean; apCount: number; note: string }>("get_mesh");
  return <><Head title={copy.mesh} lead={copy.leadMesh} /><section className="card"><p>{mesh.data ? `${mesh.data.enabled ? "on" : "off"} · ${mesh.data.apCount} · ${mesh.data.note}` : mesh.err || copy.unread}</p></section></>;
}
function Parental({ copy }: { copy: Copy }) {
  const parental = useLoad<{ enabled: boolean }>("get_parental");
  return <><Head title={copy.parental} lead={copy.leadParental} /><section className="card"><p>{parental.data ? (parental.data.enabled ? "on" : "off") : parental.err || copy.unread}</p><p className="muted">{copy.writesOff}</p></section></>;
}
function LogView({ copy }: { copy: Copy }) {
  const modem = useLoad<string[]>("get_system_log");
  const app = useLoad<{ at: string; action: string; detail: string }[]>("get_log");
  return (
    <>
      <Head title={copy.log} lead={copy.leadLog} />
      <section className="card">
        <pre>{(modem.data || []).slice(0, 20).join("\n") || modem.err || copy.empty}</pre>
        {(app.data || []).slice(0, 8).map((e) => <p key={e.at + e.action}>{e.action} · {e.detail}</p>)}
      </section>
    </>
  );
}
function Settings({ copy, snap, refresh }: { copy: Copy; snap: Snapshot; refresh: () => Promise<void> }) {
  const [url, setUrl] = useState(snap.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap.router.url);
  const [theme, setTheme] = useState(snap.theme || "auto");
  const [version, setVersion] = useState("");
  const [update, setUpdate] = useState<{ current: string; latest?: string | null; newer: boolean; notes?: string | null } | null>(null);
  const [updateErr, setUpdateErr] = useState("");
  const [updating, setUpdating] = useState(false);
  useEffect(() => {
    void invoke<string>("app_version").then(setVersion).catch(() => undefined);
    void invoke<typeof update>("check_update").then(setUpdate).catch((e) => setUpdateErr(errText(e)));
  }, []);
  async function runUpdate() {
    setUpdating(true);
    setUpdateErr("");
    try { await invoke("install_update"); }
    catch (e) { setUpdateErr(errText(e)); setUpdating(false); }
  }
  return (
    <>
      <Head title={copy.settings} lead={copy.leadSettings} />
      <section className="card" style={{ display: "grid", gap: 12 }}>
        <label>URL<input value={url} onChange={(e) => setUrl(e.target.value)} /></label>
        <label>{copy.theme}<select value={theme} onChange={(e) => setTheme(e.target.value)}><option value="auto">Auto</option><option value="light">Light</option><option value="dark">Dark</option></select></label>
        <label>{copy.language}<select value={snap.language} onChange={(e) => void invoke("set_language", { language: e.target.value }).then(refresh)}><option value="vi">Tiếng Việt</option><option value="en">English</option></select></label>
        <button className="btn primary" onClick={() => void invoke("save_settings", { routerUrl: url, provider: "auto", theme }).then(refresh)}>{copy.save}</button>
        <p className="muted">{copy.currentVersion} {version || update?.current || "—"}{update?.latest ? ` · GitHub ${update.latest}` : ""}</p>
        {update?.newer ? <p>{copy.updateAvailable} {update.latest}</p> : update ? <p className="muted">{copy.upToDate}</p> : null}
        {update?.notes && update.newer ? <p className="muted">{update.notes}</p> : null}
        {updateErr ? <p className="bad">{updateErr}</p> : null}
        <div className="row">
          <button className="btn" onClick={() => void invoke<typeof update>("check_update").then((row) => { setUpdate(row); setUpdateErr(""); }).catch((e) => setUpdateErr(errText(e)))}>{copy.checkUpdate}</button>
          {update?.newer ? <button className="btn primary" disabled={updating} onClick={() => void runUpdate()}>{updating ? copy.updating : copy.installUpdate}</button> : null}
        </div>
        <button className="btn" onClick={() => void openUrl("https://github.com/Long18/home-network-dashboard/releases")}>GitHub Releases</button>
      </section>
    </>
  );
}
