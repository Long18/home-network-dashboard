import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { gooeyToast } from "goey-toast";
import { useEffect, useState, type ReactNode } from "react";
import type { Lang } from "./i18n";
import { invalidateCache } from "./cache";
import {
  Badge, Card, Chart, Empty, Icon, KINDS, Loaded, Modal, OnOff, Rows, Segments, Signal,
  errText, fmtBytes, fmtMbps, fmtUptime, fmtWhen, useLoad,
  type Copy, type IconName, type Kind, type Load, type Point,
} from "./parts";

export type Page =
  | "overview" | "unified" | "map" | "devices" | "traffic" | "blocked"
  | "parental" | "guest" | "wireless" | "wan" | "dhcp"
  | "firewall" | "qos" | "status" | "mesh" | "log" | "settings";
type Cap = "available" | "unsupported" | "unknown";

export interface Snapshot {
  authenticated: boolean; username?: string | null; provider: string; demo: boolean;
  router: { reachable: boolean; provider: string; model?: string | null; version?: string | null; url: string };
  lock?: { lockLeft: number; lockAfter: number; loginTimes?: number } | null;
  capabilities: Record<string, Cap>; localMacs?: string[]; theme: string; language: Lang; sessionExpired: boolean;
}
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
export interface Confirm { title: string; body?: string; danger?: boolean; run: () => Promise<void> }
interface Station { mac: string; rssi?: number | null; txRate?: number | null; rxRate?: number | null; snr?: number | null; mode?: string | null }
interface Wan {
  ip?: string | null; dns?: string | null; gateway?: string | null; connected: boolean; mode?: string | null; vlan?: number | null;
  mtu?: number | null; uptimeSecs?: number | null; ipv6?: string | null; ipv6Dns?: string | null; ddns?: string | null; ntp?: string | null;
}
interface Optic { link: string; rxPower: string; txPower: string; temperature: string; voltage?: string | null; bias?: string | null }
interface Radio { id: string; ssid: string; channel?: number | null; enabled: boolean; encryption?: string | null }
interface EthPort { port: number; link: string; speed: string; rxErrors?: number | null; txErrors?: number | null; rxBytes?: number | null; txBytes?: number | null }
interface RawPoint { at: number; downloadMbps?: number | null; uploadMbps?: number | null; gap: boolean }
interface Series { name: string; points: RawPoint[] }
export interface History {
  points: RawPoint[]; note?: string | null; ssid?: Series[]; lan?: Series[];
  peakDownloadMbps?: number | null; peakUploadMbps?: number | null; downloadedBytes?: number; uploadedBytes?: number;
}

export interface PageProps {
  page: Page; copy: Copy; snap: Snapshot; devices: Device[]; samples: Point[]; traffic: Traffic | null; system: System | null;
  setConfirm: (c: Confirm | null) => void; refresh: () => Promise<void>; setPage: (p: Page) => void; setSelected: (mac: string) => void;
}

const REFRESH = 30000;
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
export const nameOf = (d: Device) => d.name || d.hostname || d.ip || d.mac;
export function capOk(snap: Snapshot, key: string) { return snap.capabilities[key] !== "unsupported"; }
export function isWifi(d: Device) { return d.portType.toLowerCase().includes("wifi") || Boolean(d.ssid); }
export function toPoints(rows: RawPoint[]): Point[] {
  return rows.map((p) => ({ at: p.at, down: p.downloadMbps ?? 0, up: p.uploadMbps ?? 0, gap: p.gap || (p.downloadMbps == null && p.uploadMbps == null) }));
}
export function deviceKind(d: Device): Kind {
  const saved = localStorage.getItem(`hnd-icon-${d.mac}`) as Kind | null;
  if (saved && KINDS.includes(saved)) return saved;
  const n = `${d.name} ${d.hostname} ${d.deviceType || ""}`.toLowerCase();
  if (/tv|tivi|chromecast/.test(n)) return "tv";
  if (/phone|android|pixel|galaxy-s/.test(n)) return "phone";
  if (/ipad|tablet/.test(n)) return "tablet";
  if (/cam|cctv/.test(n)) return "camera";
  if (/print/.test(n)) return "printer";
  if (/xbox|playstation|ps[45]|console/.test(n)) return "console";
  if (/nas|server/.test(n)) return "nas";
  return "computer";
}
/** Backend alerts name devices by MAC; show the name the owner knows. */
function withNames(text: string, devices: Device[]) {
  return text.replace(/(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}/gi, (mac) => {
    const d = devices.find((x) => same(x.mac, mac.replace(/-/g, ":")));
    return d ? nameOf(d) : mac;
  });
}
const stationOf = (load: Load<Station[]>, mac: string) => load.data?.find((s) => same(s.mac, mac));
const linkUp = (p: EthPort) => /^up$/i.test(p.link);
const KIND_LABEL: Record<Kind, [string, string]> = {
  computer: ["Máy tính", "Computer"], phone: ["Điện thoại", "Phone"], tv: ["TV", "TV"], tablet: ["Máy tính bảng", "Tablet"],
  camera: ["Camera", "Camera"], printer: ["Máy in", "Printer"], console: ["Máy chơi game", "Console"], nas: ["NAS", "NAS"],
};

export function PageBody(props: PageProps) {
  const { copy } = props;
  switch (props.page) {
    case "overview": return <Overview {...props} />;
    case "map": return <MapView {...props} />;
    case "devices": return <Devices {...props} blockedOnly={false} />;
    case "blocked": return <Devices {...props} blockedOnly />;
    case "traffic": return <TrafficPage {...props} />;
    case "wireless": return <Wifi {...props} />;
    case "guest": return <Guest copy={copy} />;
    case "wan": return <WanPage {...props} />;
    case "dhcp": return <Dhcp copy={copy} />;
    case "firewall": return <Firewall copy={copy} />;
    case "qos": return <Qos {...props} />;
    case "status": return <Status copy={copy} system={props.system} />;
    case "mesh": return <Mesh copy={copy} />;
    case "parental": return <Parental copy={copy} />;
    case "log": return <LogView copy={copy} />;
    default: return <Settings {...props} />;
  }
}

function Lead({ children }: { children: ReactNode }) { return <p className="page-lead">{children}</p>; }
function Stat({ icon, title, value, sub, pct }: { icon: IconName; title: string; value: ReactNode; sub?: ReactNode; pct?: number | null }) {
  return <Card icon={icon} title={title}><div className="metric">{value}</div>{pct != null ? <div className="bar"><span className={pct >= 85 ? "hot" : ""} style={{ width: `${Math.min(100, pct)}%` }} /></div> : null}{sub ? <div className="sub">{sub}</div> : null}</Card>;
}
function Rates({ copy, traffic }: { copy: Copy; traffic: Traffic | null }) {
  const box = (key: "down" | "up", label: string, v?: number | null) => <div><span><i className={`dot ${key}`} />{label}</span><strong>{traffic?.warmup ? "…" : v == null ? "—" : v.toFixed(1)}</strong><small>Mbps</small></div>;
  return <div className="rates">{box("down", copy.download, traffic?.downloadMbps)}{box("up", copy.upload, traffic?.uploadMbps)}</div>;
}
function DeviceCell({ d, copy }: { d: Device; copy: Copy }) {
  return <span className="device"><span className="tile-icon"><Icon name={deviceKind(d)} /></span><span className="device-text"><strong>{nameOf(d)}</strong><small>{d.mac}</small>{d.protected ? <Badge tone="info">{copy.protectedShort}</Badge> : null}</span></span>;
}

function Overview({ copy, snap, devices, samples, traffic, system, setPage, setSelected }: PageProps) {
  const wan = useLoad<Wan>("get_wan", REFRESH);
  const optic = useLoad<Optic>("get_optic", REFRESH);
  const alerts = useLoad<{ message: string; severity: string }[]>("get_alerts", REFRESH);
  const events = useLoad<{ at: string; message: string }[]>("get_events", REFRESH);
  const radios = useLoad<Radio[]>("get_wireless", REFRESH);
  const stations = useLoad<Station[]>("get_stations", REFRESH);
  const day = useLoad<History>("get_history", REFRESH, 24).data;
  const online = devices.filter((d) => d.online);
  const quick: [Page, string][] = [["unified", copy.unified], ["devices", copy.devices], ["traffic", copy.traffic], ["wireless", copy.wireless], ["wan", copy.wan], ["firewall", copy.firewall], ["log", copy.log], ["settings", copy.settings]];
  const problems = (alerts.data || []).filter((a, i, all) => all.findIndex((b) => b.message === a.message) === i);
  return (
    <>
      <Lead>{copy.leadOverview}</Lead>
      <div className="grid cols-4">
        <Stat icon="box" title={copy.system} value={snap.router.model || snap.provider} sub={system?.softwareVersion || snap.router.version || snap.provider} />
        <Stat icon="cpu" title="CPU" value={system?.cpuPercent == null ? "—" : `${system.cpuPercent}%`} pct={system?.cpuPercent} />
        <Stat icon="memory" title="RAM" value={system?.memoryPercent == null ? "—" : `${system.memoryPercent}%`} pct={system?.memoryPercent} />
        <Stat icon="clock" title={copy.uptime} value={fmtUptime(system?.uptimeSecs)} />
      </div>
      {problems.length ? <Card icon="alert" title={copy.attention} className="attention" note={problems.length}><ul className="list">{problems.map((a) => <li key={a.message}><i className={`dot ${a.severity === "bad" ? "off" : "warn"}`} /><span>{withNames(a.message, devices)}</span></li>)}</ul></Card> : null}
      <div className="grid cols-3">
        <Card icon="wan" title={copy.interfaces} action={<Diagnose copy={copy} />}>
          <Rows items={[
            [<><i className={`dot ${wan.data?.connected ? "on" : wan.data ? "off" : ""}`} />WAN</>, wan.data?.ip || (wan.loading ? "…" : wan.err || "—")],
            [<><i className={`dot ${online.some((d) => !isWifi(d)) ? "on" : ""}`} />LAN</>, `${online.filter((d) => !isWifi(d)).length} ${copy.allOf}`],
            [<><i className={`dot ${online.some(isWifi) ? "on" : ""}`} />Wi-Fi</>, `${online.filter(isWifi).length} ${copy.allOf}`],
          ]} />
        </Card>
        <Card icon="wireless" title={copy.wireless}>
          <Loaded load={radios} copy={copy}>{(rows) => <Rows items={rows.map((r) => [<><i className={`dot ${r.enabled ? "on" : ""}`} />{r.ssid}</>, r.enabled ? (r.channel != null ? `${copy.channel} ${r.channel}` : copy.active) : copy.inactive])} />}</Loaded>
        </Card>
        <Card icon="optic" title={copy.optic}>
          <Loaded load={optic} copy={copy}>{(o) => <Rows items={[[copy.connection, o.link], ["RX", `${o.rxPower} dBm`], [copy.temperature, o.temperature]]} />}</Loaded>
        </Card>
      </div>
      <Card icon="overview" title={copy.quick}>
        <div className="quick">{quick.map(([id, label]) => <button key={id} onClick={() => setPage(id)}><span className="tile-icon"><Icon name={id} /></span>{label}</button>)}</div>
      </Card>
      <div className="grid split">
        <Card icon="traffic" title={copy.live}>
          <Rates copy={copy} traffic={traffic} />
          <Chart points={samples} copy={copy} />
          <table className="table compact"><thead><tr><th></th><th className="num">↓ {copy.download}</th><th className="num">↑ {copy.upload}</th></tr></thead><tbody>
            <tr><td>{copy.peak} · {copy.last24}</td><td className="num">{fmtMbps(day?.peakDownloadMbps)}</td><td className="num">{fmtMbps(day?.peakUploadMbps)}</td></tr>
            <tr><td>{copy.total} · {copy.last24}</td><td className="num">{fmtBytes(day?.downloadedBytes)}</td><td className="num">{fmtBytes(day?.uploadedBytes)}</td></tr>
          </tbody></table>
          <p className="hint">{copy.estimated}</p>
        </Card>
        <Card icon="devices" title={copy.clients} note={`${online.length} online`}>
          {online.length ? <ul className="list links">{online.slice(0, 10).map((d) => <li key={d.mac}><button onClick={() => setSelected(d.mac)}><i className="dot on" /><span className="ellipsis">{nameOf(d)}</span><span className="list-end">{d.ip}</span><Signal rssi={stationOf(stations, d.mac)?.rssi} /></button></li>)}</ul> : <Empty>{copy.empty}</Empty>}
          {online.length > 10 ? <button className="btn" onClick={() => setPage("devices")}>{copy.viewAll} ({online.length})</button> : null}
        </Card>
      </div>
      <Card icon="clock" title={copy.recent}>
        <Loaded load={events} copy={copy} empty={copy.noEvents}>{(rows) => <ul className="list">{rows.slice(0, 8).map((e, i) => <li key={i}><span className="ellipsis">{withNames(e.message, devices)}</span><time className="list-end">{fmtWhen(e.at)}</time></li>)}</ul>}</Loaded>
      </Card>
    </>
  );
}

function Diagnose({ copy }: { copy: Copy }) {
  const [open, setOpen] = useState(false);
  const [steps, setSteps] = useState<{ id: string; ok: boolean; detail: string }[] | null>(null);
  const [err, setErr] = useState("");
  const run = () => {
    setOpen(true); setSteps(null); setErr("");
    void invoke<{ steps: { id: string; ok: boolean; detail: string }[] }>("diagnose_network").then((r) => setSteps(r.steps)).catch((e) => setErr(errText(e)));
  };
  return (
    <>
      <button className="btn small" onClick={run}>{copy.check}</button>
      {open ? <Modal label={copy.diagnosis} onClose={() => setOpen(false)}>
        <h2>{copy.diagnosis}</h2>
        {err ? <p className="bad" role="alert">{err}</p> : steps ? <ul className="list">{steps.map((s) => <li key={s.id}><i className={`dot ${s.ok ? "on" : "off"}`} /><span>{s.detail}</span></li>)}</ul> : <p className="muted" role="status">{copy.running}</p>}
        <div className="dialog-foot"><button className="btn" onClick={() => setOpen(false)}>{copy.close}</button><button className="btn primary" disabled={!steps && !err} onClick={run}>{copy.check}</button></div>
      </Modal> : null}
    </>
  );
}

function MapView({ copy, snap, devices, traffic, setSelected }: PageProps) {
  const wan = useLoad<Wan>("get_wan", REFRESH);
  const stations = useLoad<Station[]>("get_stations", REFRESH);
  const ports = useLoad<EthPort[]>("get_eth_ports", REFRESH);
  const online = devices.filter((d) => d.online);
  const groupOf = (d: Device) => d.ssid || (isWifi(d) ? copy.wifiClients : copy.wired);
  const groups = [...new Set(devices.map(groupOf))].map((name) => ({ name, rows: devices.filter((d) => groupOf(d) === name).sort((a, b) => Number(b.online) - Number(a.online)) }));
  const weak = (stations.data || []).filter((s) => s.rssi != null && s.rssi <= -75).length;
  const up = ports.data?.filter(linkUp).length;
  return (
    <>
      <Lead>{copy.leadMap}</Lead>
      <div className="topo">
        <div className="topo-side">
          <Card icon="wan" title="Internet"><div className="metric small">{wan.data?.ip || "—"}</div><div className="sub">↓ {fmtMbps(traffic?.downloadMbps, traffic?.warmup)} · ↑ {fmtMbps(traffic?.uploadMbps, traffic?.warmup)}</div></Card>
          <div className="topo-line" aria-hidden="true" />
          <Card icon="router" title={snap.router.model || "Router"}><div className="sub">{snap.router.reachable ? copy.onlineNow : copy.offline}</div>{ports.data?.length ? <div className="ports">{ports.data.map((p) => <Badge key={p.port} tone={linkUp(p) ? "ok" : ""}>LAN{p.port}</Badge>)}</div> : null}</Card>
          <Card title={copy.glance}><Rows items={[["Online", `${online.length} / ${devices.length}`], ["Wi-Fi", online.filter(isWifi).length], [copy.wired, online.filter((d) => !isWifi(d)).length], [copy.weak, stations.data ? weak || copy.none : "—"], [copy.portsUsed, up == null ? "—" : `${up} / ${ports.data!.length}`]]} /></Card>
        </div>
        <div className="topo-groups">{groups.length ? groups.map((g) => (
          <section className="topo-group" key={g.name}>
            <header><Icon name={isWifi(g.rows[0]) ? "wireless" : "dhcp"} /><h2>{g.name}</h2><span className="card-note">{g.rows.filter((d) => d.online).length} / {g.rows.length} online</span></header>
            <div className="tiles">{g.rows.map((d) => (
              <button className={`tile ${d.online ? "" : "dim"}`} key={d.mac} onClick={() => setSelected(d.mac)}>
                <span className="tile-icon"><Icon name={deviceKind(d)} /></span>
                <span className="device-text"><strong>{nameOf(d)}</strong><small>{d.ip}</small></span>
                {d.blocked ? <Badge tone="bad">{copy.blocked}</Badge> : !d.online ? <small className="muted">{copy.offline}</small> : isWifi(d) ? <Signal rssi={stationOf(stations, d.mac)?.rssi} /> : <i className="dot on" title={copy.onlineNow} />}
              </button>
            ))}</div>
          </section>
        )) : <Card><Empty>{copy.empty}</Empty></Card>}</div>
      </div>
    </>
  );
}

const askBlock = (copy: Copy, d: Device, after: () => Promise<void>): Confirm => ({
  title: `${d.blocked ? copy.unblock : copy.block} ${nameOf(d)}?`, body: d.blocked ? copy.unblockWhy : copy.blockWhy, danger: !d.blocked,
  run: async () => { await invoke("set_block", { mac: d.mac, block: !d.blocked }); await after(); },
});
const askKick = (copy: Copy, d: Device, after: () => Promise<void>): Confirm => ({
  title: `${copy.kick} ${nameOf(d)}?`, body: copy.kickWhy,
  run: async () => { await invoke("kick_device", { mac: d.mac }); await after(); },
});

function Devices({ copy, snap, devices, setConfirm, refresh, setSelected, blockedOnly }: PageProps & { blockedOnly: boolean }) {
  const [q, setQ] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [scope, setScope] = useState<"all" | "online" | "offline">("online");
  const stations = useLoad<Station[]>("get_stations", REFRESH);
  const reserved = useLoad<{ ip: string; mac: string }[]>("get_static_dhcp");
  const filter = useLoad<{ enabled: boolean; mode?: string | null }>("get_mac_filter");
  const base = blockedOnly ? devices.filter((d) => d.blocked) : devices;
  const shown = base
    .filter((d) => (blockedOnly || scope === "all" || d.online === (scope === "online")) && `${d.name} ${d.hostname} ${d.ip} ${d.mac} ${d.ssid || ""}`.toLowerCase().includes(q.trim().toLowerCase()))
    .sort((a, b) => Number(b.online) - Number(a.online) || nameOf(a).localeCompare(nameOf(b)));
  const selectable = shown.filter((d) => !d.protected);
  const chosen = selectable.filter((d) => picked.includes(d.mac));
  const allOn = selectable.length > 0 && chosen.length === selectable.length;
  const allowlist = filter.data?.mode === "whitelist";
  const canBlock = capOk(snap, "macFilter") && !allowlist;
  const canKick = capOk(snap, "kick");
  const toggle = (mac: string) => setPicked((prev) => prev.includes(mac) ? prev.filter((m) => m !== mac) : [...prev, mac]);
  const many = (title: string, body: string, danger: boolean, rows: Device[], one: (d: Device) => Promise<unknown>) => setConfirm({
    title: `${title} ${rows.length} ${copy.allOf}?`, body: `${body} ${rows.map(nameOf).join(", ")}`, danger,
    run: async () => {
      const failed: string[] = [];
      for (const d of rows) { try { await one(d); } catch { failed.push(nameOf(d)); } }
      setPicked([]);
      await refresh();
      if (failed.length) throw new Error(failed.join(", "));
    },
  });
  const toBlock = chosen.filter((d) => !d.blocked), toUnblock = chosen.filter((d) => d.blocked);
  const count = (on: boolean) => devices.filter((d) => d.online === on).length;
  return (
    <>
      <Lead>{blockedOnly ? copy.leadBlocked : copy.leadDevices}</Lead>
      {allowlist ? <p className="notice warn">{copy.allowlist}</p> : null}
      <Card className="flush">
        <div className="toolbar">
          <label className="search"><Icon name="search" /><input type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder={copy.search} aria-label={copy.search} /></label>
          {blockedOnly ? null : <Segments label={copy.state} value={scope} onChange={setScope} options={[["online", `${copy.filterOnline} ${count(true)}`], ["offline", `${copy.filterOffline} ${count(false)}`], ["all", `${copy.filterAll} ${devices.length}`]]} />}
        </div>
        <div className={`bulk ${chosen.length ? "active" : ""}`}>
          <label className="checkline"><input className="check" type="checkbox" checked={allOn} disabled={!selectable.length} onChange={() => setPicked(allOn ? [] : selectable.map((d) => d.mac))} />{chosen.length ? `${copy.selectedN} ${chosen.length}` : copy.selectAll}</label>
          {chosen.length ? <div className="row">
            {canKick && !blockedOnly ? <button className="btn small" onClick={() => many(copy.kick, copy.kickWhy, false, chosen, (d) => invoke("kick_device", { mac: d.mac }))}>{copy.kick}</button> : null}
            {canBlock && toBlock.length ? <button className="btn small danger" onClick={() => many(copy.block, copy.blockWhy, true, toBlock, (d) => invoke("set_block", { mac: d.mac, block: true }))}>{copy.block} {toBlock.length}</button> : null}
            {canBlock && toUnblock.length ? <button className="btn small" onClick={() => many(copy.unblock, copy.unblockWhy, false, toUnblock, (d) => invoke("set_block", { mac: d.mac, block: false }))}>{copy.unblock} {toUnblock.length}</button> : null}
            <button className="btn small ghost" onClick={() => setPicked([])}>{copy.clear}</button>
          </div> : null}
        </div>
        {shown.length ? <table className="table stack">
          <thead><tr><th className="pick"></th><th>{copy.device}</th><th>{copy.connection}</th><th>{copy.reservedIp}</th><th>{copy.signal}</th><th className="end">{copy.actions}</th></tr></thead>
          <tbody>{shown.map((d) => (
            <tr key={d.mac} className={picked.includes(d.mac) ? "picked" : ""}>
              <td className="pick"><input className="check" type="checkbox" disabled={d.protected} checked={!d.protected && picked.includes(d.mac)} onChange={() => toggle(d.mac)} aria-label={nameOf(d)} /></td>
              <td className="lead"><button className="plain" onClick={() => setSelected(d.mac)}><DeviceCell d={d} copy={copy} /></button></td>
              <td data-label={copy.connection}><span className="stacked"><span className="row tight"><Badge tone={isWifi(d) ? "info" : "ok"}>{d.ssid || (isWifi(d) ? "Wi-Fi" : copy.wired)}</Badge>{d.blocked ? <Badge tone="bad">{copy.blocked}</Badge> : null}</span><small><i className={`dot ${d.online ? "on" : ""}`} />{d.ip || "—"}{d.online ? "" : ` · ${copy.offline}`}</small></span></td>
              <td data-label={copy.reservedIp} className="nowrap">{reserved.data?.find((r) => same(r.mac, d.mac))?.ip || <span className="muted">—</span>}</td>
              <td data-label={copy.signal}><Signal rssi={stationOf(stations, d.mac)?.rssi} /></td>
              <td className="end"><span className="row tight">
                <button className="btn small ghost" onClick={() => setSelected(d.mac)}>{copy.details}</button>
                {canKick && !blockedOnly ? <button className="btn small" disabled={d.protected || !d.online} onClick={() => setConfirm(askKick(copy, d, refresh))}>{copy.kick}</button> : null}
                {canBlock ? <button className={`btn small ${d.blocked ? "" : "danger"}`} disabled={d.protected && !d.blocked} onClick={() => setConfirm(askBlock(copy, d, refresh))}>{d.blocked ? copy.unblock : copy.block}</button> : null}
              </span></td>
            </tr>
          ))}</tbody>
        </table> : <Empty>{blockedOnly && !base.length ? copy.noBlocked : copy.noDevices}</Empty>}
      </Card>
    </>
  );
}

export function DeviceDialog({ copy, snap, device: d, close, refresh, setConfirm }: {
  copy: Copy; snap: Snapshot; device: Device; close: () => void; refresh: () => Promise<void>; setConfirm: (c: Confirm) => void;
}) {
  const stations = useLoad<Station[]>("get_stations");
  const filter = useLoad<{ mode?: string | null }>("get_mac_filter");
  const [name, setName] = useState(d.name || "");
  const [kind, setKind] = useState<Kind>(() => deviceKind(d));
  const local = Boolean(snap.localMacs?.some((m) => same(m, d.mac)));
  const [safe, setSafe] = useState(d.protected);
  const [saving, setSaving] = useState(false);
  const sta = stationOf(stations, d.mac);
  const en = snap.language === "en";
  const act = (c: Confirm) => { close(); setConfirm(c); };
  async function save() {
    setSaving(true);
    try {
      if (name.trim() !== d.name) await invoke("set_nickname", { mac: d.mac, name: name.trim() });
      if (!local && safe !== d.protected) await invoke("set_protected", { mac: d.mac, on: safe });
      invalidateCache();
      if (kind !== deviceKind(d)) localStorage.setItem(`hnd-icon-${d.mac}`, kind);
      await refresh();
      gooeyToast.success(copy.saved);
      close();
    } catch (e) { gooeyToast.error(errText(e)); setSaving(false); }
  }
  return (
    <Modal wide label={nameOf(d)} onClose={close}>
      <form onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <div className="dialog-title"><span className="tile-icon big"><Icon name={kind} /></span><div><h2>{nameOf(d)}</h2><span className="row tight"><Badge tone={d.online ? "ok" : ""}>{d.online ? copy.onlineNow : copy.offline}</Badge>{d.blocked ? <Badge tone="bad">{copy.blocked}</Badge> : null}</span></div></div>
        <Rows items={[[copy.connection, d.ssid || (isWifi(d) ? "Wi-Fi" : copy.wired)], ["IPv4", d.ip], ["MAC", d.mac], [copy.signal, <Signal rssi={sta?.rssi} />], [copy.linkRate, sta?.txRate == null ? "—" : `↓ ${sta.txRate} · ↑ ${sta.rxRate ?? "—"} Mbps`]]} />
        <label className="field">{copy.rename}<input value={name} maxLength={80} onChange={(e) => setName(e.target.value)} placeholder={d.hostname} /></label>
        <fieldset className="kinds"><legend>{copy.iconLabel}</legend>{KINDS.map((id) => <button key={id} type="button" aria-pressed={kind === id} className={kind === id ? "active" : ""} onClick={() => setKind(id)}><Icon name={id} />{KIND_LABEL[id][en ? 1 : 0]}</button>)}</fieldset>
        <label className="checkline"><input className="check" type="checkbox" checked={local || safe} disabled={local} onChange={(e) => setSafe(e.target.checked)} /><span>{copy.protect}<small>{local ? copy.thisComputer : copy.protectWhy}</small></span></label>
        <div className="dialog-foot">
          {capOk(snap, "kick") ? <button type="button" className="btn" disabled={d.protected || !d.online} onClick={() => act(askKick(copy, d, refresh))}>{copy.kick}</button> : null}
          {capOk(snap, "macFilter") && filter.data?.mode !== "whitelist" ? <button type="button" className={`btn ${d.blocked ? "" : "danger"}`} disabled={d.protected && !d.blocked} onClick={() => act(askBlock(copy, d, refresh))}>{d.blocked ? copy.unblock : copy.block}</button> : null}
          <span className="spacer" />
          <button type="button" className="btn" onClick={close}>{copy.cancel}</button>
          <button type="submit" className="btn primary" disabled={saving}>{copy.save}</button>
        </div>
      </form>
    </Modal>
  );
}

function TrafficPage({ copy, devices, samples, traffic }: PageProps) {
  const [hours, setHours] = useState(24);
  const { data: history, err: histErr } = useLoad<History>("get_history", REFRESH, hours);
  const ssid = useLoad<{ ssid: string; downloadMbps?: number | null; uploadMbps?: number | null; sent?: number; received?: number }[]>("get_ssid_traffic", 10000);
  const biggest = Math.max(1, ...(ssid.data || []).map((r) => (r.received || 0) + (r.sent || 0)));
  return (
    <>
      <Lead>{copy.leadTraffic}</Lead>
      <Card icon="traffic" title={copy.live} note={`↓ ${fmtBytes(traffic?.received)} · ↑ ${fmtBytes(traffic?.sent)}`}>
        <Rates copy={copy} traffic={traffic} />
        <Chart points={samples} copy={copy} />
      </Card>
      <Card icon="clock" title={copy.trend} action={<Segments label={copy.trend} value={hours} onChange={setHours} options={[[24, copy.hours24], [168, copy.days7], [720, copy.days30]]} />}>
        {history ? <>
          <div className="totals">
            <div><span>{copy.downloaded}</span><strong>{fmtBytes(history.downloadedBytes)}</strong></div>
            <div><span>{copy.uploaded}</span><strong>{fmtBytes(history.uploadedBytes)}</strong></div>
            <div><span>{copy.peak} ↓</span><strong>{fmtMbps(history.peakDownloadMbps)}</strong></div>
            <div><span>{copy.peak} ↑</span><strong>{fmtMbps(history.peakUploadMbps)}</strong></div>
          </div>
          <Chart tall points={toPoints(history.points)} copy={copy} />
          <p className="hint">{copy.estimated}. {copy.keepRunning}</p>
        </> : histErr ? <Empty>{histErr}</Empty> : <div className="skel tall" />}
      </Card>
      <Destinations copy={copy} devices={devices} />
      <Card icon="wireless" title={copy.ssidTraffic}>
        <Loaded load={ssid} copy={copy}>{(rows) => <ul className="usage">{rows.map((r) => {
          const down = r.received || 0, up = r.sent || 0;
          return <li key={r.ssid}><div><strong>{r.ssid}</strong><span>{fmtBytes(down + up)}</span></div><div className="usage-bar"><i className="down" style={{ width: `${down / biggest * 100}%` }} /><i className="up" style={{ width: `${up / biggest * 100}%` }} /></div><small>↓ {fmtBytes(down)} · {fmtMbps(r.downloadMbps)} &nbsp; ↑ {fmtBytes(up)} · {fmtMbps(r.uploadMbps)}</small></li>;
        })}</ul>}</Loaded>
        <p className="hint">{copy.perDeviceWhy}</p>
      </Card>
      <div className="grid cols-2">
        <LinkTrend copy={copy} title={copy.ssidTrend} why={copy.ssidWhy} rows={history?.ssid || []} />
        <LinkTrend copy={copy} title={copy.lanTrend} why={copy.lanWhy} rows={history?.lan || []} />
      </div>
    </>
  );
}

function Destinations({ copy, devices }: { copy: Copy; devices: Device[] }) {
  const load = useLoad<{ message?: string | null; capability: Cap; source?: string | null; items: { host: string; ip: string; device?: string | null; proto?: string | null }[] }>("get_destinations", REFRESH);
  const [q, setQ] = useState("");
  const who = (ip?: string | null) => { const d = devices.find((x) => x.ip === ip); return d ? nameOf(d) : ip || "—"; };
  return (
    <Card icon="wan" title={copy.destinations} note={load.data?.items.length ? `${load.data.items.length} · ${load.data.source || ""}` : undefined}>
      <Loaded load={load} copy={copy}>{(d) => {
        if (d.capability !== "available") return <Empty>{copy.destWhy}</Empty>;
        if (!d.items.length) return <Empty>{d.message || copy.empty}</Empty>;
        const rows = d.items.filter((r) => `${r.host} ${r.ip} ${who(r.device)} ${r.device || ""}`.toLowerCase().includes(q.trim().toLowerCase()));
        return <>
          <label className="search"><Icon name="search" /><input type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder={copy.searchDest} aria-label={copy.searchDest} /></label>
          {rows.length ? <table className="table stack"><thead><tr><th>{copy.website}</th><th>IP</th><th>{copy.device}</th><th>{copy.protocol}</th></tr></thead><tbody>{rows.slice(0, 200).map((r, i) => <tr key={i}><td className="lead"><strong>{r.host || r.ip}</strong></td><td data-label="IP">{r.ip}</td><td data-label={copy.device}>{who(r.device)}</td><td data-label={copy.protocol}>{r.proto?.toUpperCase() || "—"}</td></tr>)}</tbody></table> : <Empty>{copy.empty}</Empty>}
        </>;
      }}</Loaded>
    </Card>
  );
}

function LinkTrend({ copy, title, why, rows }: { copy: Copy; title: string; why: string; rows: Series[] }) {
  const [pick, setPick] = useState("");
  const current = rows.find((r) => r.name === pick) || rows[0];
  return <Card title={title}>{current ? <><Segments label={title} value={current.name} onChange={setPick} options={rows.map((r) => [r.name, r.name] as const)} /><Chart points={toPoints(current.points)} copy={copy} /></> : <Empty>{copy.noHistory}</Empty>}<p className="hint">{why}</p></Card>;
}

function Wifi({ copy, devices, setSelected }: PageProps) {
  const radios = useLoad<Radio[]>("get_wireless", REFRESH);
  const stations = useLoad<Station[]>("get_stations", REFRESH);
  return (
    <>
      <Lead>{copy.leadWifi}</Lead>
      {radios.data?.length ? <div className="grid cols-3">{radios.data.map((r, i) => <Card key={`${r.id}-${i}`} icon="wireless" title={r.ssid || "—"} action={<OnOff on={r.enabled} copy={copy} />}><Rows items={[[copy.channel, r.channel], [copy.security, r.encryption]]} /></Card>)}</div> : <Card icon="wireless" title={copy.wireless}><Loaded load={radios} copy={copy}>{() => null}</Loaded></Card>}
      <Card icon="devices" title={copy.stations} note={stations.data?.length}>
        <Loaded load={stations} copy={copy}>{(rows) => <table className="table stack"><thead><tr><th>{copy.device}</th><th>{copy.signal}</th><th>SNR</th><th>{copy.mode}</th><th>↓ / ↑ Mbps</th></tr></thead><tbody>{[...rows].sort((a, b) => (b.rssi ?? -999) - (a.rssi ?? -999)).map((s) => {
          const d = devices.find((x) => same(x.mac, s.mac));
          return <tr key={s.mac}><td className="lead">{d ? <button className="plain" onClick={() => setSelected(d.mac)}><DeviceCell d={d} copy={copy} /></button> : <span className="mono">{s.mac}</span>}</td><td data-label={copy.signal}><Signal rssi={s.rssi} /></td><td data-label="SNR">{s.snr != null ? `${s.snr} dB` : "—"}</td><td data-label={copy.mode}>{s.mode || "—"}</td><td data-label="↓ / ↑ Mbps">{s.txRate ?? "—"} / {s.rxRate ?? "—"}</td></tr>;
        })}</tbody></table>}</Loaded>
      </Card>
    </>
  );
}

function Guest({ copy }: { copy: Copy }) {
  const guest = useLoad<{ ssid: string; enabled: boolean }>("get_guest");
  return <><Lead>{copy.leadGuest}</Lead><Card icon="guest" title={copy.guest} action={guest.data ? <OnOff on={guest.data.enabled} copy={copy} /> : null}><Loaded load={guest} copy={copy}>{(g) => <Rows items={[["SSID", g.ssid]]} />}</Loaded><p className="hint">{copy.writesOff}</p></Card></>;
}
function Parental({ copy }: { copy: Copy }) {
  const parental = useLoad<{ enabled: boolean }>("get_parental");
  return <><Lead>{copy.leadParental}</Lead><Card icon="parental" title={copy.parental} action={parental.data ? <OnOff on={parental.data.enabled} copy={copy} /> : null}>{parental.data ? null : <Loaded load={parental} copy={copy}>{() => null}</Loaded>}<p className="hint">{copy.writesOff}</p></Card></>;
}
function Mesh({ copy }: { copy: Copy }) {
  const mesh = useLoad<{ enabled: boolean; apCount: number; note: string }>("get_mesh");
  return <><Lead>{copy.leadMesh}</Lead><Card icon="mesh" title="EasyMesh" action={mesh.data ? <OnOff on={mesh.data.enabled} copy={copy} /> : null}><Loaded load={mesh} copy={copy}>{(m) => <><Rows items={[[copy.nodes, m.apCount]]} />{m.note ? <p className="hint">{m.note}</p> : null}</>}</Loaded></Card></>;
}

function WanPage({ copy, samples, traffic }: PageProps) {
  const wan = useLoad<Wan>("get_wan", REFRESH);
  const optic = useLoad<Optic>("get_optic", REFRESH);
  return (
    <>
      <Lead>{copy.leadWan}</Lead>
      <div className="grid cols-2">
        <Card icon="wan" title={copy.connection} action={wan.data ? <Badge tone={wan.data.connected ? "ok" : "bad"}>{wan.data.connected ? copy.onlineNow : copy.offline}</Badge> : null}>
          <Loaded load={wan} copy={copy}>{(w) => <Rows items={[["IPv4", w.ip], ["Gateway", w.gateway], ["DNS", w.dns], [copy.mode, w.mode], [copy.vlan, w.vlan], [copy.mtu, w.mtu], [copy.uptime, fmtUptime(w.uptimeSecs)], [copy.ipv6, w.ipv6], [copy.ipv6dns, w.ipv6Dns], ["DDNS", w.ddns], ["NTP", w.ntp]]} />}</Loaded>
        </Card>
        <div className="grid">
          <Card icon="optic" title={copy.optic}><Loaded load={optic} copy={copy}>{(o) => <Rows items={[[copy.connection, o.link], ["RX", `${o.rxPower} dBm`], ["TX", `${o.txPower} dBm`], [copy.temperature, o.temperature], [copy.voltage, o.voltage], [copy.bias, o.bias]]} />}</Loaded></Card>
          <Card icon="traffic" title={copy.live}><Rates copy={copy} traffic={traffic} /><Chart points={samples} copy={copy} /></Card>
        </div>
      </div>
    </>
  );
}

function Dhcp({ copy }: { copy: Copy }) {
  type Lease = { ip: string; hostname: string; mac: string };
  const clients = useLoad<Lease[]>("get_dhcp", REFRESH);
  const pools = useLoad<Lease[]>("get_dhcp_pools");
  const reserved = useLoad<Lease[]>("get_static_dhcp");
  const table = (rows: Lease[]) => <table className="table stack"><thead><tr><th>{copy.device}</th><th>IP</th><th>MAC</th></tr></thead><tbody>{rows.map((d) => <tr key={d.mac + d.ip}><td className="lead"><strong>{d.hostname || d.mac}</strong></td><td data-label="IP" className="nowrap">{d.ip}</td><td data-label="MAC" className="mono">{d.mac || "—"}</td></tr>)}</tbody></table>;
  return (
    <>
      <Lead>{copy.leadDhcp}</Lead>
      <Card icon="dhcp" title={copy.pools}><Loaded load={pools} copy={copy}>{(rows) => <Rows items={rows.map((d) => [d.hostname || copy.pools, d.ip])} />}</Loaded></Card>
      <Card icon="settings" title={copy.reserved} note={reserved.data?.length || undefined}><Loaded load={reserved} copy={copy}>{table}</Loaded></Card>
      <Card icon="devices" title={copy.dhcpClients} note={clients.data?.length}><Loaded load={clients} copy={copy}>{table}</Loaded></Card>
    </>
  );
}

function Firewall({ copy }: { copy: Copy }) {
  const fw = useLoad<{ name: string; target: string; enabled: boolean }[]>("get_firewall");
  const ports = useLoad<{ name: string; destIp: string; destPort?: string; proto?: string; srcDport?: string; enabled?: boolean }[]>("get_port_forwards");
  const dmz = useLoad<string | null>("get_dmz");
  const alg = useLoad<{ name: string; enabled: boolean }[]>("get_alg");
  return (
    <>
      <Lead>{copy.leadFw}</Lead>
      <div className="grid cols-2">
        <Card icon="firewall" title={copy.firewall}><Loaded load={fw} copy={copy}>{(rows) => <Rows items={[...rows.map((r): [ReactNode, ReactNode] => [rows.length === 1 ? copy.firewallLevel : r.name, r.target || <OnOff on={r.enabled} copy={copy} />]), ["DMZ", dmz.loading ? "…" : dmz.err || dmz.data || copy.dmzOff]]} />}</Loaded></Card>
        <Card icon="qos" title={copy.alg}><Loaded load={alg} copy={copy}>{(rows) => <Rows items={rows.map((a) => [a.name, <OnOff on={a.enabled} copy={copy} />])} />}</Loaded></Card>
      </div>
      <Card icon="wan" title={copy.portForward} note={ports.data?.length || undefined}>
        <Loaded load={ports} copy={copy} empty={copy.noForward}>{(rows) => <table className="table stack"><thead><tr><th>{copy.service}</th><th>{copy.protocol}</th><th>{copy.from}</th><th>{copy.to}</th><th>{copy.state}</th></tr></thead><tbody>{rows.map((p, i) => <tr key={i}><td className="lead"><strong>{p.name || "—"}</strong></td><td data-label={copy.protocol}>{p.proto || "—"}</td><td data-label={copy.from}>{p.srcDport || "—"}</td><td data-label={copy.to}>{p.destIp}{p.destPort ? `:${p.destPort}` : ""}</td><td data-label={copy.state}><OnOff on={p.enabled !== false} copy={copy} /></td></tr>)}</tbody></table>}</Loaded>
      </Card>
    </>
  );
}

function Qos({ copy, snap, devices, setConfirm, refresh }: PageProps) {
  const qos = useLoad<{ enabled?: boolean; managedMacs: string[]; rules?: { name: string; sourceIp: string; dscp: string }[] }>("get_qos");
  const can = capOk(snap, "qosDscp");
  const on = (mac: string) => Boolean(qos.data?.managedMacs.some((m) => same(m, mac)));
  const ask = (d: Device) => setConfirm({
    title: `${on(d.mac) ? copy.stopPriority : copy.priority} ${nameOf(d)}?`, body: on(d.mac) ? undefined : copy.qosWhy,
    run: async () => { await invoke("set_qos", { mac: d.mac, dscp: 46, enabled: !on(d.mac) }); await Promise.all([qos.reload(), refresh()]); },
  });
  return (
    <>
      <Lead>{copy.leadQos}</Lead>
      <Card icon="qos" title={copy.rules} action={qos.data ? <OnOff on={Boolean(qos.data.enabled)} copy={copy} /> : null}>
        <Loaded load={qos} copy={copy}>{(q) => q.rules?.length ? <Rows items={q.rules.map((r) => [r.name || r.sourceIp, `${r.sourceIp} · DSCP ${r.dscp}`])} /> : <Empty>{copy.empty}</Empty>}</Loaded>
      </Card>
      {can && qos.data ? <Card icon="devices" title={copy.devices}>
        <ul className="list roomy">{devices.filter((d) => d.online).map((d) => <li key={d.mac}><DeviceCell d={d} copy={copy} /><span className="list-end row tight">{on(d.mac) ? <Badge tone="ok">{copy.prioritized}</Badge> : null}<button className="btn small" disabled={d.protected && !on(d.mac)} onClick={() => ask(d)}>{on(d.mac) ? copy.stopPriority : copy.priority}</button></span></li>)}</ul>
      </Card> : null}
    </>
  );
}

function Status({ copy, system }: { copy: Copy; system: System | null }) {
  const ports = useLoad<EthPort[]>("get_eth_ports", REFRESH);
  const optic = useLoad<Optic>("get_optic", REFRESH);
  const pct = (v?: number | null) => v == null ? "—" : `${v}%`;
  return (
    <>
      <Lead>{copy.leadStatus}</Lead>
      <div className="grid cols-3">
        <Stat icon="cpu" title="CPU" value={pct(system?.cpuPercent)} pct={system?.cpuPercent} />
        <Stat icon="memory" title="RAM" value={pct(system?.memoryPercent)} pct={system?.memoryPercent} />
        <Stat icon="clock" title={copy.uptime} value={fmtUptime(system?.uptimeSecs)} />
      </div>
      <div className="grid cols-2">
        <Card icon="box" title={copy.system} action={<Diagnose copy={copy} />}><Rows items={[[copy.vendor, system?.vendor], [copy.hardware, system?.hardwareVersion], [copy.software, system?.softwareVersion], [copy.releaseTime, system?.releaseTime], [copy.ont, [system?.ponMode, system?.ontStatus, system?.ontId].filter(Boolean).join(" · ")], [copy.serial, system?.serial]]} /></Card>
        <Card icon="optic" title={copy.optic}><Loaded load={optic} copy={copy}>{(o) => <Rows items={[[copy.connection, o.link], ["RX", `${o.rxPower} dBm`], ["TX", `${o.txPower} dBm`], [copy.temperature, o.temperature]]} />}</Loaded></Card>
      </div>
      <Card icon="dhcp" title={copy.ports}>
        <Loaded load={ports} copy={copy}>{(rows) => <table className="table stack"><thead><tr><th>{copy.port}</th><th>{copy.speed}</th><th className="num">↓ {copy.download}</th><th className="num">↑ {copy.upload}</th><th className="num">{copy.errors}</th></tr></thead><tbody>{rows.map((p) => {
          const errors = p.rxErrors == null && p.txErrors == null ? null : (p.rxErrors || 0) + (p.txErrors || 0);
          return <tr key={p.port}><td className="lead"><span className="row tight"><strong>LAN{p.port}</strong><Badge tone={linkUp(p) ? "ok" : ""}>{linkUp(p) ? copy.connected : copy.noLink}</Badge></span></td><td data-label={copy.speed}>{linkUp(p) ? p.speed : "—"}</td><td data-label={`↓ ${copy.download}`} className="num">{fmtBytes(p.txBytes)}</td><td data-label={`↑ ${copy.upload}`} className="num">{fmtBytes(p.rxBytes)}</td><td data-label={copy.errors} className={`num ${errors ? "warn" : ""}`}>{errors ?? "—"}</td></tr>;
        })}</tbody></table>}</Loaded>
      </Card>
    </>
  );
}

function LogView({ copy }: { copy: Copy }) {
  const modem = useLoad<string[]>("get_system_log");
  const app = useLoad<{ at: string; action: string; detail: string; ok?: boolean }[]>("get_log");
  const [tab, setTab] = useState<"modem" | "app">("modem");
  const [q, setQ] = useState("");
  const hit = (s: string) => s.toLowerCase().includes(q.trim().toLowerCase());
  return (
    <>
      <Lead>{copy.leadLog}</Lead>
      <Card className="flush">
        <div className="toolbar"><label className="search"><Icon name="search" /><input type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder={copy.filterLog} aria-label={copy.filterLog} /></label><Segments label={copy.log} value={tab} onChange={setTab} options={[["modem", copy.modemLog], ["app", copy.appLog]]} /></div>
        {tab === "modem" ? <Loaded load={modem} copy={copy}>{(rows) => { const lines = rows.filter(hit); return lines.length ? <ol className="log">{lines.slice(0, 500).map((line, i) => <li key={i} className={/error|critical|alert/i.test(line) ? "bad" : /warn/i.test(line) ? "warn" : ""}>{line}</li>)}</ol> : <Empty>{copy.empty}</Empty>; }}</Loaded>
          : <Loaded load={app} copy={copy}>{(rows) => { const lines = rows.filter((e) => hit(`${e.action} ${e.detail}`)); return lines.length ? <ul className="list padded">{lines.map((e, i) => <li key={i}><i className={`dot ${e.ok === false ? "off" : "on"}`} /><span className="ellipsis"><strong>{e.action}</strong> {e.detail}</span><time className="list-end">{fmtWhen(e.at)}</time></li>)}</ul> : <Empty>{copy.empty}</Empty>; }}</Loaded>}
      </Card>
    </>
  );
}

function SavedPassword({ en }: { en: boolean }) {
  const [saved, setSaved] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let stop = false;
    void invoke<string | null>("saved_username").then((u) => { if (!stop) setSaved(Boolean(u)); }).catch((e) => { if (!stop) setError(errText(e)); });
    return () => { stop = true; };
  }, []);
  const change = async () => {
    setBusy(true); setError("");
    try { setSaved(await invoke<boolean>("set_saved_password", { save: !saved })); }
    catch (e) { setError(errText(e)); }
    finally { setBusy(false); }
  };
  return (
    <Card icon="router" title={en ? "Saved password" : "Mật khẩu đã lưu"}>
      <div className="setting">
        <span>{saved == null ? "—" : saved
          ? (en ? "Saved in the OS keychain. The app signs in automatically when it opens." : "Đã lưu trong keychain của hệ điều hành. App tự đăng nhập khi mở.")
          : (en ? "The password is not saved. Save it to sign in automatically next time." : "Chưa lưu mật khẩu. Lưu để lần sau tự đăng nhập.")}</span>
        <button className={`btn ${saved ? "" : "primary"}`} disabled={busy || saved == null} onClick={() => void change()}>
          {saved ? (en ? "Forget password" : "Xóa mật khẩu đã lưu") : (en ? "Save password" : "Lưu mật khẩu")}
        </button>
      </div>
      {error ? <p className="bad" role="alert">{error}</p> : null}
    </Card>
  );
}

function Settings({ copy, snap, refresh }: PageProps) {
  type Update = { current: string; latest?: string | null; newer: boolean; notes?: string | null };
  const routerUrl = snap.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap.router.url;
  const [url, setUrl] = useState(routerUrl);
  const [updateErr, setUpdateErr] = useState("");
  const [busy, setBusy] = useState("");
  const version = useLoad<string>("app_version");
  const updates = useLoad<Update>("check_update");
  const update = updates.data;
  const check = async () => {
    setBusy("check"); setUpdateErr("");
    await updates.reload();
    setBusy("");
  };
  const store = async (nextUrl: string, theme: string) => {
    try { await invoke("save_settings", { routerUrl: nextUrl, provider: "auto", theme }); await refresh(); gooeyToast.success(copy.saved); }
    catch (e) { gooeyToast.error(errText(e)); }
  };
  const language = async (value: Lang) => {
    try { await invoke("set_language", { language: value }); await refresh(); } catch (e) { gooeyToast.error(errText(e)); }
  };
  const install = async () => {
    setBusy("install"); setUpdateErr("");
    try { await invoke("install_update"); } catch (e) { setUpdateErr(errText(e)); setBusy(""); }
  };
  return (
    <div className="settings">
      <Lead>{copy.leadSettings}</Lead>
      <Card icon="router" title={copy.connectionSettings}>
        <form className="inline-form" onSubmit={(e) => { e.preventDefault(); void store(url.trim(), snap.theme || "auto"); }}>
          <label className="field">{copy.modemAddress}<input value={url} inputMode="url" onChange={(e) => setUrl(e.target.value)} /></label>
          <button className="btn primary" disabled={!url.trim() || url.trim() === routerUrl}>{copy.save}</button>
        </form>
      </Card>
      {!snap.demo ? <SavedPassword en={snap.language === "en"} /> : null}
      <Card icon="sun" title={copy.appearance}>
        <div className="setting"><span>{copy.theme}</span><Segments label={copy.theme} value={snap.theme || "auto"} onChange={(v) => void store(routerUrl, v)} options={[["auto", copy.auto], ["light", copy.light], ["dark", copy.dark]]} /></div>
        <div className="setting"><span>{copy.language}</span><Segments label={copy.language} value={snap.language === "en" ? "en" : "vi"} onChange={(v) => void language(v as Lang)} options={[["vi", "Tiếng Việt"], ["en", "English"]]} /></div>
      </Card>
      <Card icon="box" title={copy.updates} action={update ? <Badge tone={update.newer ? "warn" : "ok"}>{update.newer ? `${copy.updateAvailable} ${update.latest}` : copy.upToDate}</Badge> : null}>
        <Rows items={[[copy.currentVersion, version.data || update?.current], ["GitHub", update?.latest]]} />
        {update?.newer && update.notes ? <p className="notes">{update.notes}</p> : null}
        {updateErr || updates.err ? <p className="bad" role="alert">{updateErr || updates.err}</p> : null}
        <div className="row">
          {update?.newer ? <button className="btn primary" disabled={Boolean(busy)} onClick={() => void install()}>{busy === "install" ? copy.updating : copy.installUpdate}</button> : null}
          <button className="btn" disabled={Boolean(busy)} onClick={() => void check()}>{busy === "check" ? copy.running : copy.checkUpdate}</button>
          <button className="btn ghost" onClick={() => void openUrl("https://github.com/Long18/home-network-dashboard/releases")}>GitHub Releases</button>
        </div>
      </Card>
    </div>
  );
}
