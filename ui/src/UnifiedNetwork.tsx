import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Modal } from "./parts";
import { cached, isFresh, putCache, readCached } from "./cache";
import "./styles/unified.css";

interface Port {
  name: string; up: boolean; speed: string;
  downBytes: number | null; upBytes: number | null;
  downMbps: number | null; upMbps: number | null; errors: number | null;
}
interface Wifi { id: string; ssid: string; enabled: boolean; channel: number | null; band: string }
interface RouterNode {
  id: string; parent: string; source: string; name: string; kind: string; role: string;
  ip: string; mac: string; model: string; firmware: string; status: string; error: string;
  warnings: string[]; updatedAt: number | null; cpu: string; memory: number | null;
  uptime: number | null; connection: string; rssi: number | null; linkSpeed: string;
  latencyMs: number | null; downloadMbps: number | null; uploadMbps: number | null;
  ports: Port[]; wireless: Wifi[]; history: { down: number; up: number }[];
}
interface Client {
  mac: string; name: string; ip: string; ips: string[]; parent: string; connection: string;
  ssid: string; online: boolean; stale: boolean; rssi: number | null;
  downloadMbps: number | null; uploadMbps: number | null; connectedSecs: number | null;
  mode: string; sources: string[];
}
interface Config { id: string; name: string; url: string; kind: string; username: string; parent: string; mac: string; sessionOnly?: boolean }
export interface FoundRouter { ip: string; url: string; kind: string; name: string; parent: string }
interface Data { nodes: RouterNode[]; clients: Client[]; routers: Config[] }

const PATHS = {
  router: "M5 12h14a2 2 0 012 2v5H3v-5a2 2 0 012-2zm2 4h.01M11 16h.01M7 12V5m10 7V5M4 5a4 4 0 016 0m4 0a4 4 0 016 0",
  internet: "M12 3a9 9 0 100 18 9 9 0 000-18zM3 12h18M12 3c5 5 5 13 0 18-5-5-5-13 0-18z",
  phone: "M8 3h8a1 1 0 011 1v16a1 1 0 01-1 1H8a1 1 0 01-1-1V4a1 1 0 011-1zm4 15h.01",
  computer: "M3 5h18v12H3V5zm-1 15h20",
  camera: "M3 7h13v11H3V7zm13 3 5-3v11l-5-3",
  tv: "M3 5h18v13H3V5zm6 16h6",
};

function Svg({ path }: { path: string }) {
  return <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={path} /></svg>;
}
function devicePath(c: Client) {
  const n = c.name.toLowerCase();
  if (/phone|android|pixel|tablet|ipad/.test(n)) return PATHS.phone;
  if (/cam|cctv|nomi/.test(n)) return PATHS.camera;
  if (/tv|tivi/.test(n)) return PATHS.tv;
  return PATHS.computer;
}
function rate(v: number | null | undefined) { return v == null ? "—" : `${v.toFixed(v > 0 && v < 1 ? 2 : 1)} Mbps`; }
function bytes(v: number | null) {
  if (v == null) return "—";
  if (v < 1024) return `${v} B`;
  if (v < 1024 ** 2) return `${(v / 1024).toFixed(1)} KB`;
  if (v < 1024 ** 3) return `${(v / 1024 ** 2).toFixed(1)} MB`;
  return `${(v / 1024 ** 3).toFixed(2)} GB`;
}
function duration(v: number | null) {
  if (v == null) return "—";
  const d = Math.floor(v / 86400), h = Math.floor(v / 3600) % 24, m = Math.floor(v / 60) % 60;
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m`;
}
function linkClass(c: string) {
  if (/5\s*g/i.test(c)) return "five";
  if (/2[.,]4|2g/i.test(c)) return "two";
  if (/wifi|wi-fi|wlan|ssid/i.test(c)) return "wifi";
  if (/lan|eth|wan/i.test(c)) return "wired";
  return "unknown";
}
function errorText(e: unknown) {
  const s = String(e);
  try { return JSON.parse(s).message || s; } catch { return s; }
}
function clientKey(c: Client) { return c.mac || `${c.parent}:${c.ip}:${c.name}`; }

export function UnifiedNetwork({ en, demo, traffic }: {
  en: boolean; demo: boolean;
  traffic: { downloadMbps: number | null; uploadMbps: number | null; warmup: boolean } | null;
}) {
  const l = (vi: string, english: string) => en ? english : vi;
  const [data, setData] = useState<Data | null>(() => cached<Data>("get_unified_network", { force: false })?.data ?? null);
  const [busy, setBusy] = useState(() => !cached("get_unified_network", { force: false }));
  const [error, setError] = useState("");
  const [auto, setAuto] = useState(true);
  const [selected, setSelected] = useState("main");
  const [selectedClient, setSelectedClient] = useState("");
  const [showOffline, setShowOffline] = useState(false);
  const [collapsed, setCollapsed] = useState<string[]>([]);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState("");
  const [form, setForm] = useState<Config | null>(null);
  const [password, setPassword] = useState("");
  const [formError, setFormError] = useState("");
  const [saving, setSaving] = useState(false);
  const [found, setFound] = useState<FoundRouter[]>([]);
  const [scanning, setScanning] = useState(false);
  const [manual, setManual] = useState(false);
  const [remember, setRemember] = useState(true);
  const scanId = useRef(0);
  const [remove, setRemove] = useState<Config | null>(null);
  const [nickname, setNickname] = useState("");
  const canvas = useRef<HTMLDivElement>(null);
  const details = useRef<HTMLElement>(null);
  const mounted = useRef(true);
  const [lines, setLines] = useState<{ id: string; d: string; kind: string }[]>([]);

  const load = useCallback(async (force = false) => {
    setBusy(true);
    try {
      let next: Data;
      if (force) {
        next = await invoke<Data>("get_unified_network", { force: true });
        putCache("get_unified_network", next, { force: false });
      } else {
        next = await readCached<Data>("get_unified_network", { force: false });
      }
      if (mounted.current) { setData(next); setError(""); }
    } catch (e) {
      if (mounted.current) setError(errorText(e));
    } finally {
      if (mounted.current) setBusy(false);
    }
  }, []);

  useEffect(() => {
    mounted.current = true;
    if (!isFresh("get_unified_network", { force: false })) void load();
    else setBusy(false);
    return () => { mounted.current = false; scanId.current++; };
  }, [load]);

  useEffect(() => {
    if (!auto) return;
    const id = window.setInterval(() => {
      if (!document.hidden) void load();
    }, 30000);
    return () => window.clearInterval(id);
  }, [auto, load]);

  useLayoutEffect(() => {
    const el = canvas.current;
    if (!el || !data) return;
    const draw = () => {
      const box = el.getBoundingClientRect();
      const positions = new Map<string, DOMRect>();
      el.querySelectorAll<HTMLElement>("[data-un-node]").forEach((n) => {
        positions.set(n.dataset.unNode!, n.getBoundingClientRect());
      });
      const next: { id: string; d: string; kind: string }[] = [];
      for (const n of data.nodes) {
        const a = positions.get(n.parent || "__internet");
        const b = positions.get(n.id);
        if (!a || !b) continue;
        const x1 = a.left + a.width / 2 - box.left;
        const y1 = a.bottom - box.top;
        const x2 = b.left + b.width / 2 - box.left;
        const y2 = b.top - box.top;
        const mid = (y1 + y2) / 2;
        const blocked = [...positions.entries()].some(([id, r]) =>
          id !== n.id && id !== n.parent && r.top >= a.bottom && r.bottom <= b.top &&
          r.left <= b.left + b.width / 2 && r.right >= b.left + b.width / 2
        );
        const side = Math.max(2, b.left - box.left - 6);
        const endY = b.top + 24 - box.top;
        const d = blocked
          ? `M ${x1} ${y1} V ${y1 + 12} H ${side} V ${endY} H ${b.left - box.left}`
          : `M ${x1} ${y1} C ${x1} ${mid}, ${x2} ${mid}, ${x2} ${y2}`;
        next.push({ id: n.id, d, kind: n.status === "online" ? linkClass(n.connection) : "stale" });
      }
      setLines(next);
    };
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(el);
    el.querySelectorAll("[data-un-node]").forEach((n) => observer.observe(n));
    return () => observer.disconnect();
  }, [data, showOffline, collapsed]);

  const nodes = data?.nodes || [];
  const clients = data?.clients || [];
  const online = clients.filter((c) => c.online && !c.stale);
  const weak = online.filter((c) => c.rssi != null && c.rssi <= -75);
  const node = nodes.find((n) => n.id === selected) || nodes[0];
  const client = clients.find((c) => clientKey(c) === selectedClient);
  const nameOf = (c: Client) => c.name || c.ip || c.mac || l("Chưa đặt tên", "Unnamed");
  const routerName = (id: string) => nodes.find((n) => n.id === id)?.name || "—";

  const status = (n: RouterNode) => ({
    online: l("Trực tuyến", "Online"),
    offline: l("Không truy cập được", "Unreachable"),
    stale: l("Dữ liệu cũ", "Stale data"),
    paused: l("Cần đăng nhập", "Login required"),
    unknown: l("Chưa đọc", "Not read"),
  }[n.status] || n.status);
  const role = (n: RouterNode) => ({
    main: l("Router chính", "Main router"),
    controller: "Mesh Controller",
    agent: "Mesh Agent",
    secondary: n.kind === "ping" ? l("Chỉ kiểm tra ping", "Ping only") : l("Router phụ", "Secondary router"),
  }[n.role] || n.kind);
  const warning = (w: string) => {
    if (w === "ping") return l("Router này chỉ được kiểm tra bằng ping; chưa đọc được thiết bị và chỉ số bên trong.", "This router is monitored by ping only; its devices and internal metrics are unavailable.");
    if (w === "logout") return l("Chưa xác nhận đăng xuất. Phiên quản trị có thể còn mở đến khi hết hạn.", "Logout was not confirmed. The admin session may remain open until it expires.");
    if (w === "keychain") return l("Không lưu được mật khẩu vào keychain. Mật khẩu chỉ được giữ trong phiên này.", "Could not save the password to the keychain. It is kept for this session only.");
    return l(`Không đọc được: ${w === "devices" ? "thiết bị" : w}`, `Could not read: ${w}`);
  };
  const conn = (c: string) => c || l("Chưa rõ kết nối", "Connection unknown");

  function selectRouter(id: string) {
    setSelected(id);
    setSelectedClient("");
    if (window.innerWidth < 1280) {
      window.setTimeout(() => details.current?.scrollIntoView({ behavior: "smooth", block: "nearest" }), 0);
    }
  }
  function selectClient(c: Client) {
    setSelected(c.parent);
    setSelectedClient(clientKey(c));
    setNickname(c.name);
    if (window.innerWidth < 1280) {
      window.setTimeout(() => details.current?.scrollIntoView({ behavior: "smooth", block: "nearest" }), 0);
    }
  }
  function choose(r: FoundRouter, parent?: string) {
    setForm((f) => f ? {
      ...f,
      name: r.name,
      url: r.url,
      kind: r.kind,
      parent: parent && parent !== "main" ? parent : r.parent || "main",
      username: f.username === "admin" || f.username === "root" || !f.username ? (r.kind === "openwrt" ? "root" : "admin") : f.username,
    } : f);
  }
  async function scan(parent = "main") {
    const id = ++scanId.current;
    setScanning(true);
    setFound([]);
    setFormError("");
    try {
      const rows = await invoke<FoundRouter[]>("scan_secondary_routers");
      if (id !== scanId.current) return;
      setFound(rows);
      if (rows.length) choose(rows[0], parent);
    } catch (e) {
      if (id === scanId.current) setFormError(errorText(e));
    } finally {
      if (id === scanId.current) setScanning(false);
    }
  }
  function add(parent = "main") {
    setForm({ id: "", name: "", url: "", kind: "zte", username: "admin", parent, mac: "" });
    setPassword("");
    setFormError("");
    setManual(false);
    setRemember(true);
    void scan(parent);
  }
  function edit(id: string) {
    const c = data?.routers.find((r) => r.id === id);
    if (!c) return;
    scanId.current++;
    setScanning(false);
    setManual(true);
    setRemember(!c.sessionOnly);
    setForm({ ...c });
    setPassword("");
    setFormError("");
  }
  async function save() {
    if (!form) return;
    setSaving(true);
    setFormError("");
    try {
      const next = await invoke<Data>("save_secondary_router", { input: { router: form, password, remember } });
      putCache("get_unified_network", next, { force: false });
      setData(next);
      const saved = next.routers.find((r) => form.id ? r.id === form.id : !data?.routers.some((o) => o.id === r.id));
      if (saved) selectRouter(saved.id);
      setForm(null);
      setPassword("");
    } catch (e) {
      setFormError(errorText(e));
    } finally {
      setSaving(false);
    }
  }
  async function removeRouter() {
    if (!remove) return;
    setSaving(true);
    try {
      const next = await invoke<Data>("remove_secondary_router", { id: remove.id });
      putCache("get_unified_network", next, { force: false });
      setData(next);
      setRemove(null);
      selectRouter("main");
      setError("");
    } catch (e) {
      setError(errorText(e));
      setRemove(null);
      void load();
    } finally {
      setSaving(false);
    }
  }

  function renderBranch(n: RouterNode, seen: Set<string>): ReactNode {
    if (seen.has(n.id)) return null;
    const nextSeen = new Set(seen).add(n.id);
    const rows = clients.filter((c) => c.parent === n.id && (showOffline || (c.online && !c.stale)));
    const children = nodes.filter((c) => c.parent === n.id);
    const closed = collapsed.includes(n.id);
    const count = online.filter((c) => c.parent === n.id).length;
    return (
      <div className="un-branch" key={n.id}>
        <div data-un-node={n.id} className={`un-router ${n.id === "main" ? "un-main" : ""} ${node?.id === n.id && !client ? "selected" : ""} ${n.status !== "online" ? "unavailable" : ""}`}>
          <button className="un-router-head" onClick={() => selectRouter(n.id)} aria-pressed={node?.id === n.id && !client}>
            <span className="un-icon"><Svg path={PATHS.router} /></span>
            <span className="un-router-title"><strong>{n.name}</strong><span>{role(n)} · {n.ip || "—"}</span></span>
            <span className={`un-status ${n.status}`}><i />{status(n)}</span>
          </button>
          {n.parent ? <div className="un-uplink"><i className={`un-key ${linkClass(n.connection)}`} />{conn(n.connection)}{n.linkSpeed ? ` · ${n.linkSpeed}` : ""}{n.rssi != null ? ` · ${n.rssi} dBm` : ""}</div> : null}
          {n.error ? <p className="un-error">{n.error}</p> : null}
          <div className="un-router-metrics">
            {n.kind === "ping" ? (
              <span>Ping <b>{n.latencyMs != null && n.status === "online" ? `${n.latencyMs} ms` : "—"}</b></span>
            ) : (
              <>
                {(n.role !== "agent" || n.cpu) && <span>CPU <b>{n.cpu || "—"}</b></span>}
                {(n.role !== "agent" || n.memory != null) && <span>RAM <b>{n.memory != null ? `${n.memory}%` : "—"}</b></span>}
                {(n.role !== "agent" || n.downloadMbps != null) && <span>↓ <b>{rate(n.downloadMbps)}</b></span>}
              </>
            )}
            {n.kind === "ping" && rows.length === 0 ? <span>{l("Chưa đọc được danh sách thiết bị", "Device list unavailable")}</span> : (
              <button className="un-collapse" aria-expanded={!closed} onClick={() => setCollapsed((v) => closed ? v.filter((id) => id !== n.id) : [...v, n.id])}>
                {count} {l("thiết bị", "devices")} {closed ? "▸" : "▾"}
              </button>
            )}
          </div>
          {!closed && rows.length > 0 ? (
            <div className="un-clients">
              {rows.map((c) => (
                <button key={clientKey(c)} className={`un-client ${linkClass(c.connection)} ${selectedClient === clientKey(c) ? "selected" : ""} ${!c.online || c.stale ? "inactive" : ""}`} onClick={() => selectClient(c)}>
                  <span className="un-device-icon"><Svg path={devicePath(c)} /></span>
                  <span className="un-client-text"><strong>{c.name || l("Chưa đặt tên", "Unnamed")}</strong><span>{c.ip || c.mac || "—"}</span></span>
                  <span className="un-client-signal">{c.stale ? l("Cũ", "Stale") : !c.online ? l("Offline", "Offline") : c.rssi != null ? <span className={c.rssi <= -75 ? "warn" : ""}>{c.rssi} dBm</span> : conn(c.connection)}</span>
                </button>
              ))}
            </div>
          ) : null}
        </div>
        {children.length > 0 ? <div className="un-children">{children.map((c) => renderBranch(c, nextSeen))}</div> : null}
      </div>
    );
  }

  const main = nodes.find((n) => n.id === "main");
  const shown = clients.filter((c) =>
    (showOffline || (c.online && !c.stale)) &&
    (!filter || c.parent === filter) &&
    `${c.name} ${c.ips.join(" ")} ${c.mac} ${c.ssid} ${routerName(c.parent)}`.toLowerCase().includes(query.toLowerCase())
  );
  const config = node ? data?.routers.find((r) => r.id === node.source && r.id === node.id) : undefined;

  // Exclude descendants when choosing an upstream router.
  const parentOptions = nodes.filter((n) => {
    if (!form?.id) return true;
    let current: RouterNode | undefined = n;
    const seen = new Set<string>();
    while (current && !seen.has(current.id)) {
      if (current.id === form.id || current.source === form.id) return false;
      seen.add(current.id);
      const parent: string = current.parent;
      current = nodes.find((x) => x.id === parent);
    }
    return true;
  });

  const alerts: { id: string; text: string }[] = [];
  for (const n of nodes) {
    if (n.status !== "online" && n.error) alerts.push({ id: n.id, text: `${n.name}: ${n.error}` });
    for (const p of n.ports) {
      if (n.status === "online" && p.up && /^10\s/.test(p.speed)) {
        alerts.push({ id: `${n.id}-${p.name}`, text: l(`${n.name} · ${p.name} chỉ kết nối ở 10 Mbps.`, `${n.name} · ${p.name} is linked at only 10 Mbps.`) });
      }
      if (n.status === "online" && p.errors != null && p.errors > 0) {
        alerts.push({ id: `${n.id}-${p.name}-err`, text: l(`${n.name} · ${p.name}: ${p.errors} lỗi truyền nhận.`, `${n.name} · ${p.name}: ${p.errors} transmission errors.`) });
      }
    }
  }

  return (
    <div className="unified">
      <div className="un-heading">
        <p className="page-lead">{l("Tất cả router, điểm Mesh và thiết bị trong một sơ đồ.", "All routers, mesh points and devices in one map.")}{demo ? " · Demo" : ""}</p>
        <div className="row">
          <label className="un-toggle"><input type="checkbox" checked={auto} onChange={(e) => setAuto(e.target.checked)} />{l("Tự làm mới", "Auto refresh")}</label>
          <button className="btn" disabled={busy || saving} onClick={() => void load(true)}>{busy ? l("Đang đọc…", "Reading…") : l("Làm mới", "Refresh")}</button>
          <button className="btn primary" disabled={demo || saving} title={demo ? l("Đăng nhập router thật để thêm router phụ", "Sign in to a real router to add secondary routers") : undefined} onClick={() => add()}>+ {l("Thêm router", "Add router")}</button>
        </div>
      </div>
      {error ? <p className="card bad" role="alert">{error}</p> : null}
      {!data ? <div className="card muted">{busy ? l("Đang đọc dữ liệu các router…", "Reading router data…") : l("Chưa có dữ liệu.", "No data.")}</div> : (
        <>
          <div className="un-summary">
            <div className="card"><span>{l("Router và điểm Mesh", "Routers and mesh points")}</span><strong>{nodes.filter((n) => n.status === "online").length}<small> / {nodes.length}</small></strong><div className="sub">{l("đang đọc được", "currently reachable")}</div></div>
            <div className="card"><span>{l("Thiết bị trực tuyến", "Online devices")}</span><strong>{online.length}</strong><div className="sub">{clients.length} {l("thiết bị được ghi nhận", "devices recorded")}</div></div>
            <div className="card"><span>{l("Internet · router chính", "Internet · main router")}</span><strong className="un-internet">↓ {rate(traffic && !traffic.warmup ? traffic.downloadMbps : main?.downloadMbps)}</strong><div className="sub">↑ {rate(traffic && !traffic.warmup ? traffic.uploadMbps : main?.uploadMbps)}</div></div>
            <div className="card"><span>{l("Wi-Fi yếu", "Weak Wi-Fi")}</span><strong className={weak.length ? "warn" : ""}>{weak.length}</strong><div className="sub">{l("Tín hiệu từ −75 dBm trở xuống", "Signal at −75 dBm or lower")}</div></div>
          </div>

          {nodes.length === 1 && !demo ? <div className="card un-empty"><strong>{l("Thêm router phụ để xem toàn bộ mạng", "Add a secondary router to see the whole network")}</strong><p className="muted">{l("Thêm ZTE Controller để đọc cả các điểm Mesh của nó. Router khác như Xiaomi có thể thêm ở chế độ chỉ kiểm tra ping. Việc thêm router không thay đổi cấu hình mạng.", "Add the ZTE Controller to read its mesh points as well. Other routers, such as Xiaomi, can be added in ping-only mode. Adding a router does not change network settings.")}</p></div> : null}

          <div className="un-layout">
            <section className="card un-map-card">
              <div className="un-section-head"><strong>{l("Sơ đồ kết nối", "Connection map")}</strong><label className="un-toggle"><input type="checkbox" checked={showOffline} onChange={(e) => setShowOffline(e.target.checked)} />{l("Hiện thiết bị offline / dữ liệu cũ", "Show offline / stale devices")}</label></div>
              <div className="un-canvas" ref={canvas}>
                <svg className="un-lines" aria-hidden="true">{lines.map((line) => <path key={line.id} d={line.d} className={line.kind} />)}</svg>
                <div className="un-internet-wrap"><div className="un-internet-node" data-un-node="__internet"><Svg path={PATHS.internet} /><strong>Internet</strong></div></div>
                {main ? renderBranch(main, new Set()) : null}
              </div>
              <div className="un-legend"><span><i className="un-key wired" />{l("Có dây", "Wired")}</span><span><i className="un-key five" />5 GHz</span><span><i className="un-key two" />2.4 GHz</span><span><i className="un-key wifi" />Wi-Fi</span><span><i className="un-key unknown" />{l("Chưa rõ", "Unknown")}</span><span className="muted">{l("Chọn router hoặc thiết bị để xem chi tiết", "Select a router or device for details")}</span></div>
            </section>

            <aside className="card un-details" ref={details}>
              {client ? (
                <>
                  <div className="un-detail-head"><span className="un-icon"><Svg path={devicePath(client)} /></span><div><strong>{nameOf(client)}</strong><div className="sub">{client.stale ? l("Dữ liệu cũ", "Stale data") : client.online ? l("Trực tuyến", "Online") : "Offline"}</div></div></div>
                  <dl className="un-kv">
                    <dt>{l("Kết nối vào", "Connected to")}</dt><dd><button className="un-link" onClick={() => selectRouter(client.parent)}>{routerName(client.parent)}</button></dd>
                    <dt>{l("Kết nối", "Connection")}</dt><dd>{conn(client.connection)}</dd>
                    <dt>Wi-Fi</dt><dd>{client.ssid || "—"}</dd>
                    <dt>IP</dt><dd>{client.ips.length ? client.ips.join(", ") : "—"}</dd>
                    <dt>MAC</dt><dd>{client.mac || "—"}</dd>
                    <dt>{l("Tín hiệu", "Signal")}</dt><dd>{client.rssi != null ? `${client.rssi} dBm` : "—"}</dd>
                    <dt>{l("Chuẩn Wi-Fi", "Wi-Fi mode")}</dt><dd>{client.mode || "—"}</dd>
                    <dt>{l("Tải xuống", "Download")}</dt><dd>{client.stale ? "—" : rate(client.downloadMbps)}</dd>
                    <dt>{l("Tải lên", "Upload")}</dt><dd>{client.stale ? "—" : rate(client.uploadMbps)}</dd>
                    <dt>{l("Thời gian kết nối", "Connected for")}</dt><dd>{duration(client.connectedSecs)}</dd>
                    <dt>{l("Nguồn dữ liệu", "Data sources")}</dt><dd>{client.sources.join(", ") || "—"}</dd>
                  </dl>
                  {client.mac ? <form className="un-rename" onSubmit={(e) => {
                    e.preventDefault();
                    void invoke("set_nickname", { mac: client.mac, name: nickname }).then(() => load()).catch((err) => setError(errorText(err)));
                  }}><label>{l("Tên thiết bị", "Device name")}<input value={nickname} onChange={(e) => setNickname(e.target.value)} /></label><button className="btn" type="submit">{l("Lưu tên", "Save name")}</button></form> : null}
                </>
              ) : node ? (
                <>
                  <div className="un-detail-head"><span className="un-icon"><Svg path={PATHS.router} /></span><div><strong>{node.name}</strong><div className="sub">{role(node)} · {status(node)}</div></div></div>
                  {node.error ? <p className="un-error">{node.error}</p> : null}
                  <dl className="un-kv">
                    <dt>IP</dt><dd>{node.ip || "—"}</dd>
                    <dt>MAC</dt><dd>{node.mac || "—"}</dd>
                    <dt>Model</dt><dd>{node.model || "—"}</dd>
                    <dt>Firmware</dt><dd>{node.firmware || "—"}</dd>
                    {node.parent ? <><dt>{l("Nối với", "Uplink")}</dt><dd>{routerName(node.parent)} · {conn(node.connection)}{node.linkSpeed ? ` · ${node.linkSpeed}` : ""}</dd></> : null}
                    {node.rssi != null ? <><dt>{l("Tín hiệu Mesh", "Mesh signal")}</dt><dd>{node.rssi} dBm</dd></> : null}
                    {node.kind === "ping" ? <><dt>Ping</dt><dd>{node.status === "online" && node.latencyMs != null ? `${node.latencyMs} ms` : "—"}</dd></> : <>
                      <dt>CPU</dt><dd>{node.cpu || "—"}</dd>
                      <dt>RAM</dt><dd>{node.memory != null ? `${node.memory}%` : "—"}</dd>
                      <dt>Uptime</dt><dd>{duration(node.uptime)}</dd>
                    </>}
                    <dt>{l("Cập nhật", "Updated")}</dt><dd>{node.updatedAt ? new Date(node.updatedAt * 1000).toLocaleTimeString(en ? "en-US" : "vi-VN") : "—"}</dd>
                  </dl>
                  {[...new Set(node.warnings)].map((w) => <p className="un-warning" key={w}>{warning(w)}</p>)}
                  {node.history.length > 0 ? <TrafficChart history={node.history} en={en} /> : null}
                  {node.ports.length > 0 ? <>
                    <h3>{l("Cổng mạng", "Network ports")}</h3>
                    <div className="un-ports">{node.ports.map((p) => <div key={p.name} className={`un-port ${p.up ? "up" : ""}`}><div><strong>{p.name}</strong><span>{p.up ? p.speed || l("Đã nối", "Up") : l("Không nối", "No link")}</span></div><small>↓ {rate(node.status === "online" ? p.downMbps : null)} · ↑ {rate(node.status === "online" ? p.upMbps : null)}</small><small>↓ {bytes(p.downBytes)} · ↑ {bytes(p.upBytes)}</small>{p.errors != null ? <small>{l("Lỗi", "Errors")}: {p.errors}</small> : null}</div>)}</div>
                  </> : null}
                  {node.wireless.some((w) => w.enabled) ? <>
                    <h3>Wi-Fi</h3>
                    {node.wireless.filter((w) => w.enabled).map((w, i) => <div className="statline" key={`${w.id}-${i}`}><span>{w.ssid}</span><span className="muted">{w.band}{w.channel != null ? ` · CH ${w.channel}` : ""}</span></div>)}
                  </> : null}
                  {config ? <div className="row un-actions"><button className="btn" onClick={() => edit(config.id)}>{l("Sửa / kết nối lại", "Edit / reconnect")}</button><button className="btn bad" onClick={() => setRemove(config)}>{l("Xóa khỏi dashboard", "Remove from dashboard")}</button></div> : null}
                  {node.role === "agent" ? <p className="sub">{l("Thông tin điểm Mesh này được đọc qua Controller.", "This mesh point is read through its Controller.")}</p> : null}
                </>
              ) : null}
            </aside>
          </div>

          <div className="grid-2">
            <section className="card">
              <div className="un-section-head"><strong>{l("Phân bố thiết bị", "Device distribution")}</strong><span className="sub">{online.length} online</span></div>
              {nodes.map((n) => {
                const count = online.filter((c) => c.parent === n.id).length;
                return <button className="un-distribution" key={n.id} onClick={() => selectRouter(n.id)}><span>{n.name}</span><span className="un-track"><i style={{ width: `${online.length ? count / online.length * 100 : 0}%` }} /></span><b>{n.kind === "ping" ? "—" : count}</b></button>;
              })}
            </section>
            <section className="card">
              <div className="un-section-head"><strong>{l("Cần chú ý", "Needs attention")}</strong><span className="sub">{alerts.length + weak.length}</span></div>
              {alerts.map((a) => <p className="un-warning" key={a.id}>{a.text}</p>)}
              {weak.map((c) => <button className="un-weak" key={clientKey(c)} onClick={() => selectClient(c)}><span>{nameOf(c)} · {routerName(c.parent)}</span><span className="warn">{c.rssi} dBm</span></button>)}
              {!alerts.length && !weak.length ? <p className="muted">{l("Không phát hiện cảnh báo từ dữ liệu hiện có.", "No warnings in the available data.")}</p> : null}
            </section>
          </div>

          <section className="card">
            <div className="un-section-head"><strong>{l("Thiết bị trên tất cả LAN", "Devices across all LANs")}</strong><span className="sub">{shown.length} {l("thiết bị", "devices")}</span></div>
            <div className="un-filters">
              <input aria-label={l("Tìm thiết bị", "Search devices")} placeholder={l("Tìm tên, IP, MAC…", "Search name, IP, MAC…")} value={query} onChange={(e) => setQuery(e.target.value)} />
              <select aria-label={l("Lọc theo router", "Filter by router")} value={filter} onChange={(e) => setFilter(e.target.value)}><option value="">{l("Tất cả router", "All routers")}</option>{nodes.map((n) => <option key={n.id} value={n.id}>{n.name}</option>)}</select>
            </div>
            <div className="un-table-wrap"><table className="un-table">
              <thead><tr><th>{l("Thiết bị", "Device")}</th><th>IP</th><th>Router</th><th>{l("Kết nối", "Connection")}</th><th>{l("Tín hiệu", "Signal")}</th><th>↓ / ↑</th></tr></thead>
              <tbody>{shown.map((c) => <tr key={clientKey(c)}>
                <td><button className="un-link" onClick={() => selectClient(c)}>{nameOf(c)}</button><div className="sub">{c.mac}</div></td>
                <td>{c.ip || "—"}</td><td>{routerName(c.parent)}</td>
                <td><i className={`un-key ${linkClass(c.connection)}`} /> {conn(c.connection)}{c.ssid ? <div className="sub">{c.ssid}</div> : null}</td>
                <td className={c.rssi != null && c.rssi <= -75 ? "warn" : ""}>{c.rssi != null ? `${c.rssi} dBm` : "—"}</td>
                <td>{c.stale ? l("Dữ liệu cũ", "Stale data") : !c.online ? "Offline" : c.downloadMbps == null && c.uploadMbps == null ? "—" : `${rate(c.downloadMbps)} / ${rate(c.uploadMbps)}`}</td>
              </tr>)}</tbody>
            </table></div>
            {!shown.length ? <p className="muted">{l("Không có thiết bị phù hợp.", "No matching devices.")}</p> : null}
            <p className="sub un-note">{l("Thiết bị được gộp theo MAC. Dấu — nghĩa là router không cung cấp chỉ số đó hoặc chưa đủ dữ liệu.", "Devices are merged by MAC address. A dash means the router does not provide that metric or there is not enough data yet.")}</p>
          </section>
        </>
      )}

      {form ? <Modal label={form.id ? l("Sửa router phụ", "Edit secondary router") : l("Thêm router phụ", "Add secondary router")} onClose={() => { if (!saving) { scanId.current++; setForm(null); setPassword(""); } }}><form className="un-form" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <h2>{form.id ? l("Sửa router phụ", "Edit secondary router") : l("Thêm router phụ", "Add secondary router")}</h2>
        {!manual ? <>
          <div className="un-section-head">
            <strong role="status">{scanning ? l("Đang tự động quét router…", "Scanning for routers…") : found.length ? l(`Tìm thấy ${found.length} router`, `Found ${found.length} router${found.length === 1 ? "" : "s"}`) : l("Chưa tìm thấy router mới", "No new routers found")}</strong>
            <button type="button" className="btn small" disabled={scanning || saving} onClick={() => void scan()}>{l("Quét lại", "Scan again")}</button>
          </div>
          {scanning ? <div className="skel" aria-hidden="true" /> : null}
          {found.length ? <div className="un-found" role="radiogroup" aria-label={l("Router tìm thấy", "Discovered routers")}>
            {found.map((r) => <label key={r.ip} className={form.url === r.url ? "selected" : ""}>
              <input type="radio" name="discovered-router" checked={form.url === r.url} disabled={saving} onChange={() => { choose(r); setPassword(""); }} />
              <span><strong>{r.name}</strong><span className="sub">{r.ip}{r.kind === "ping" ? l(" · chỉ ping", " · ping only") : ""}</span></span>
            </label>)}
          </div> : null}
          {!scanning && !found.length ? <p className="sub">{l("Máy tính cần truy cập được mạng của router. Bạn có thể quét lại hoặc nhập địa chỉ thủ công.", "This computer must be able to reach the router's network. Scan again or enter the address manually.")}</p> : null}
        </> : <>
          <label>{l("Loại router", "Router type")}<select value={form.kind} onChange={(e) => setForm({ ...form, kind: e.target.value, username: e.target.value === "openwrt" && form.username === "admin" ? "root" : form.username })}>
            <option value="zte">ZTE H196A</option><option value="huawei">Huawei</option><option value="openwrt">OpenWrt</option><option value="ping">{l("Router khác (Xiaomi…) · chỉ ping", "Other router (Xiaomi…) · ping only")}</option>
          </select></label>
          <label>{l("Tên hiển thị", "Display name")}<input autoFocus value={form.name} maxLength={80} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder="ZTE UC" /></label>
          <label>{l("Địa chỉ router", "Router address")}<input required value={form.url} onChange={(e) => setForm({ ...form, url: e.target.value })} placeholder={form.kind === "zte" ? "https://192.168.2.253" : "192.168.1.2"} /></label>
          <label>{l("Nối với router", "Connected to router")}<select value={form.parent} onChange={(e) => setForm({ ...form, parent: e.target.value })}>{parentOptions.map((n) => <option key={n.id} value={n.id}>{n.name} · {n.ip}</option>)}</select></label>
        </>}
        {!manual && !form.url ? null : form.kind !== "ping" ? <>
          <label>{l("Tên đăng nhập", "Username")}<input required autoComplete="username" value={form.username} onChange={(e) => setForm({ ...form, username: e.target.value })} /></label>
          <label>{l("Mật khẩu", "Password")}<input type="password" autoComplete="current-password" required={!form.id} value={password} onChange={(e) => setPassword(e.target.value)} placeholder={form.id ? l("Để trống nếu giữ mật khẩu cũ", "Leave blank to keep current password") : ""} /></label>
          <label className="checkline"><input className="check" type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />{l("Lưu mật khẩu để tự đăng nhập", "Save password for automatic sign-in")}</label>
          <p className="sub">{remember ? l("Mật khẩu được lưu trong keychain của hệ điều hành. App chỉ đọc dữ liệu và đăng xuất sau mỗi lần đọc.", "The password is stored in the OS keychain. The app only reads data and logs out after each read.") : l("Mật khẩu chỉ được giữ đến khi đóng app hoặc đăng xuất.", "The password is kept only until you close the app or sign out.")}</p>
        </> : <p className="sub">{l("Chế độ này kiểm tra router có phản hồi hay không và dùng dữ liệu cổng nối từ router phía trên.", "This mode checks whether the router responds and uses uplink data from its parent router.")}</p>}
        {!form.id ? <button type="button" className="btn small ghost" disabled={saving} onClick={() => {
          if (!manual) { scanId.current++; setScanning(false); setManual(true); }
          else { setManual(false); setForm({ ...form, name: "", url: "", kind: "zte" }); void scan(); }
        }}>{manual ? l("Tự động quét router", "Scan for routers automatically") : l("Nhập địa chỉ thủ công", "Enter address manually")}</button> : null}
        {formError ? <p className="bad" role="alert">{formError}</p> : null}
        <div className="dialog-foot"><button type="button" className="btn" disabled={saving} onClick={() => { scanId.current++; setForm(null); setPassword(""); }}>{l("Hủy", "Cancel")}</button><button type="submit" className="btn primary" disabled={saving || (!manual && (scanning || !form.url))}>{saving ? l("Đang kết nối…", "Connecting…") : l("Lưu và kết nối", "Save and connect")}</button></div>
      </form></Modal> : null}

      {remove ? <Modal label={l("Xóa router", "Remove router")} onClose={() => { if (!saving) setRemove(null); }}>
        <strong>{l(`Xóa ${remove.name} khỏi dashboard?`, `Remove ${remove.name} from the dashboard?`)}</strong>
        <p className="muted">{l("Chỉ xóa router và mật khẩu đã lưu trong app. Cấu hình mạng giữ nguyên.", "Only the router and its saved password are removed from the app. Network settings remain unchanged.")}</p>
        <div className="dialog-foot"><button className="btn" disabled={saving} onClick={() => setRemove(null)}>{l("Hủy", "Cancel")}</button><button className="btn primary" disabled={saving} onClick={() => void removeRouter()}>{l("Xóa", "Remove")}</button></div>
      </Modal> : null}
    </div>
  );
}

function TrafficChart({ history, en }: { history: { down: number; up: number }[]; en: boolean }) {
  const rows = history.length === 1 ? [history[0], history[0]] : history;
  const max = Math.max(1, ...rows.flatMap((r) => [r.down, r.up]));
  const points = (key: "down" | "up") => rows.map((r, i) => `${i / (rows.length - 1) * 300},${76 - r[key] / max * 68}`).join(" ");
  return <div className="un-chart"><div className="un-section-head"><h3>{en ? "WAN traffic" : "Lưu lượng WAN"}</h3><span className="sub">{en ? "Peak" : "Cao nhất"} {max.toFixed(1)} Mbps</span></div><svg viewBox="0 0 300 80" preserveAspectRatio="none" role="img" aria-label={en ? "WAN traffic chart" : "Biểu đồ lưu lượng WAN"}><polyline points={points("down")} fill="none" stroke="var(--down)" strokeWidth="2" vectorEffect="non-scaling-stroke" /><polyline points={points("up")} fill="none" stroke="var(--up)" strokeWidth="2" vectorEffect="non-scaling-stroke" /></svg><div className="un-legend"><span className="ok">↓ {en ? "Download" : "Tải xuống"}</span><span style={{ color: "var(--up)" }}>↑ {en ? "Upload" : "Tải lên"}</span></div></div>;
}
