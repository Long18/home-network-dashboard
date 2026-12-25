import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { GooeyToaster, gooeyToast } from "goey-toast";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState } from "react";
import { t, type Lang } from "./i18n";

type Page = "overview" | "devices" | "wifi" | "traffic" | "internet" | "security" | "system" | "settings";
type Cap = "available" | "unsupported" | "unknown";

interface Snapshot {
  authenticated: boolean;
  username?: string | null;
  provider: string;
  demo: boolean;
  router: { reachable: boolean; provider: string; model?: string | null; version?: string | null; url: string };
  lock?: { lockLeft: number; lockAfter: number } | null;
  capabilities: Record<string, Cap>;
  localMacs: string[];
  protected: string[];
  theme: string;
  language: Lang;
  sessionExpired: boolean;
}

interface Device {
  ip: string;
  mac: string;
  name: string;
  hostname: string;
  portType: string;
  ssid?: string | null;
  online: boolean;
  blocked: boolean;
  protected: boolean;
}

interface Reading<T> {
  value: T | null;
  source: string;
  at: string;
  reason?: string | null;
}

interface Traffic {
  warmup: boolean;
  uploadMbps: number | null;
  downloadMbps: number | null;
}

const PAGES: Page[] = ["overview", "devices", "wifi", "traffic", "internet", "security", "system", "settings"];

function errText(e: unknown) {
  const raw = String(e);
  try {
    return JSON.parse(raw).message || raw;
  } catch {
    return raw;
  }
}

function applyTheme(theme: string) {
  const dark = theme === "dark" || (theme === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

function Chart({ samples }: { samples: { down: number; up: number }[] }) {
  const w = 320;
  const h = 140;
  const max = Math.max(1, ...samples.flatMap((s) => [s.down, s.up]));
  const line = (key: "down" | "up") =>
    samples
      .map((s, i) => {
        const x = samples.length < 2 ? 0 : (i / (samples.length - 1)) * w;
        const y = h - (s[key] / max) * (h - 8) - 4;
        return `${i ? "L" : "M"}${x},${y}`;
      })
      .join(" ");
  return (
    <svg className="chart" viewBox={`0 0 ${w} ${h}`} role="img">
      <path d={line("down")} fill="none" stroke="var(--down)" strokeWidth="2" />
      <path d={line("up")} fill="none" stroke="var(--up)" strokeWidth="2" />
    </svg>
  );
}

export function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [page, setPage] = useState<Page>("overview");
  const [menu, setMenu] = useState(false);
  const [palette, setPalette] = useState(false);
  const [query, setQuery] = useState("");
  const [devices, setDevices] = useState<Device[]>([]);
  const [samples, setSamples] = useState<{ down: number; up: number }[]>([]);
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
    if (next.authenticated) {
      setDevices(await invoke<Device[]>("list_devices"));
    } else {
      setDevices([]);
    }
  }

  useEffect(() => {
    void (async () => {
      try {
        await invoke("detect_router", { demo: null });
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
      void invoke<Traffic>("get_traffic")
        .then((traffic) => {
          if (traffic.warmup) return;
          setSamples((prev) => [...prev.slice(-47), { down: traffic.downloadMbps ?? 0, up: traffic.uploadMbps ?? 0 }]);
        })
        .catch(() => undefined);
      void refresh().catch(() => undefined);
    }, 4000);
    return () => window.clearInterval(id);
  }, [snap?.authenticated]);

  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === "k") {
        ev.preventDefault();
        setPalette((v) => !v);
      }
      if (ev.key === "Escape") {
        setPalette(false);
        setConfirm(null);
        setMenu(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const labels = useMemo(
    () => ({
      overview: copy.overview,
      devices: copy.devices,
      wifi: copy.wifi,
      traffic: copy.traffic,
      internet: copy.internet,
      security: copy.security,
      system: copy.system,
      settings: copy.settings,
    }),
    [copy],
  );

  if (busy) {
    return (
      <div className="main">
        <div className="skel" />
        <div className="skel" />
      </div>
    );
  }

  if (!snap?.authenticated) {
    return <Login copy={copy} error={error} lock={snap?.lock} onDone={refresh} setError={setError} />;
  }

  return (
    <>
    <GooeyToaster theme={document.documentElement.dataset.theme === "dark" ? "dark" : "light"} />
    <div className="shell">
      <nav className={`nav ${menu ? "open" : ""}`}>
        <strong>{copy.app}</strong>
        {PAGES.map((id) => (
          <button key={id} className={page === id ? "active" : ""} onClick={() => { setPage(id); setMenu(false); }}>
            <span>{labels[id]}</span>
          </button>
        ))}
        <button onClick={() => void invoke("logout").then(refresh)}>{copy.logout}</button>
      </nav>
      <main className="main">
        <div className="top">
          <button className="btn" onClick={() => setMenu((v) => !v)}>{labels[page]}</button>
          <span className="muted">{snap.demo ? "Demo" : snap.router.model || snap.provider}</span>
        </div>
        {error ? <p className="bad">{error}</p> : null}
        <AnimatePresence mode="wait">
          <motion.div key={page} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.18 }}>
            <PageBody page={page} copy={copy} snap={snap} devices={devices} samples={samples} setDevices={setDevices} setConfirm={setConfirm} refresh={refresh} setError={setError} />
          </motion.div>
        </AnimatePresence>
      </main>
      <nav className="bottom">
        {(["overview", "devices", "traffic", "settings"] as Page[]).map((id) => (
          <button key={id} className={page === id ? "active" : ""} onClick={() => setPage(id)}>{labels[id]}</button>
        ))}
      </nav>
      {palette ? (
        <div className="dialog-back" onClick={() => setPalette(false)}>
          <div className="card palette" onClick={(e) => e.stopPropagation()}>
            <input autoFocus value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Cmd+K" />
            {PAGES.filter((id) => labels[id].toLowerCase().includes(query.toLowerCase())).map((id) => (
              <button key={id} className="btn" onClick={() => { setPage(id); setPalette(false); }}>{labels[id]}</button>
            ))}
          </div>
        </div>
      ) : null}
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

function Login({
  copy,
  error,
  lock,
  onDone,
  setError,
}: {
  copy: ReturnType<typeof t>;
  error: string;
  lock?: Snapshot["lock"];
  onDone: () => Promise<void>;
  setError: (v: string) => void;
}) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  async function enter(demo: string | null) {
    try {
      setError("");
      await invoke("detect_router", { demo });
      await invoke("login", { username: demo ? "demo" : username, password: demo ? "demo" : password });
      setPassword("");
      await onDone();
    } catch (e) {
      setError(errText(e));
    }
  }
  return (
    <form className="login card" onSubmit={(e) => { e.preventDefault(); void enter(null); }}>
      <h1>{copy.login}</h1>
      {lock?.lockLeft ? <p className="bad">{lock.lockLeft}s</p> : null}
      {error ? <p className="bad">{error}</p> : null}
      <label>{copy.username}<input value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" /></label>
      <label>{copy.password}<input type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" /></label>
      <button className="btn primary" type="submit">{copy.login}</button>
      <div className="row">
        <button className="btn" type="button" onClick={() => void enter("huawei")}>{copy.demoHuawei}</button>
        <button className="btn" type="button" onClick={() => void enter("openwrt")}>{copy.demoOpenwrt}</button>
      </div>
    </form>
  );
}

function PageBody(props: {
  page: Page;
  copy: ReturnType<typeof t>;
  snap: Snapshot;
  devices: Device[];
  samples: { down: number; up: number }[];
  setDevices: (d: Device[]) => void;
  setConfirm: (c: { title: string; run: () => Promise<void> } | null) => void;
  refresh: () => Promise<void>;
  setError: (v: string) => void;
}) {
  const { page, copy } = props;
  if (page === "overview") return <Overview {...props} />;
  if (page === "devices") return <Devices {...props} />;
  if (page === "wifi") return <Wifi copy={copy} />;
  if (page === "traffic") return <TrafficPage {...props} />;
  if (page === "internet") return <Internet copy={copy} samples={props.samples} />;
  if (page === "security") return <Security copy={copy} devices={props.devices} setConfirm={props.setConfirm} refresh={props.refresh} />;
  if (page === "system") return <System copy={copy} />;
  return <Settings copy={copy} snap={props.snap} refresh={props.refresh} />;
}

function Overview({ copy, devices, samples }: { copy: ReturnType<typeof t>; devices: Device[]; samples: { down: number; up: number }[] }) {
  const [overview, setOverview] = useState<{
    traffic: Reading<Traffic>;
    wan: Reading<{ connected: boolean; ip?: string | null }>;
    system: Reading<{ cpuPercent?: number | null; memoryPercent?: number | null }>;
    optic: Reading<{ rxPower: string }>;
  } | null>(null);
  const [alerts, setAlerts] = useState<{ message: string; severity: string }[]>([]);
  const [events, setEvents] = useState<{ at: string; message: string }[]>([]);
  useEffect(() => {
    void invoke<typeof overview>("get_overview").then(setOverview).catch(() => undefined);
    void invoke<typeof alerts>("get_alerts").then(setAlerts).catch(() => undefined);
    void invoke<typeof events>("get_events").then(setEvents).catch(() => undefined);
  }, []);
  const last = samples[samples.length - 1];
  return (
    <>
      <section className="card">
        <div className="top">
          <strong className={overview?.wan.value?.connected ? "ok" : "warn"}>
            Internet: {overview?.wan.value?.connected ? copy.online : overview?.wan.reason || copy.unread}
          </strong>
          <DiagnoseButton copy={copy} />
        </div>
        <p className="muted">{copy.source}: {overview?.wan.source || "…"}</p>
      </section>
      <section className="grid">
        <div className="card" style={{ gridColumn: "span 2" }}>
          <div>{copy.download} {last ? `${last.down.toFixed(2)} Mbps` : "—"}</div>
          <div>{copy.upload} {last ? `${last.up.toFixed(2)} Mbps` : "—"}</div>
          <Chart samples={samples} />
        </div>
        <div className="card" style={{ gridColumn: "span 2" }}>
          <strong>{copy.attention}</strong>
          {alerts.length ? alerts.map((a) => <p key={a.message} className={a.severity === "bad" ? "bad" : "warn"}>{a.message}</p>) : <p className="muted">{copy.empty}</p>}
        </div>
        <div className="card"><strong>{copy.devices}</strong><p>{devices.filter((d) => d.online).length}</p></div>
        <div className="card"><strong>{copy.wifi}</strong><p>{devices.filter((d) => d.online && d.portType.toLowerCase().includes("wifi")).length}</p></div>
        <div className="card"><strong>{copy.modem}</strong><p>{overview?.system.value?.cpuPercent ?? "—"}% CPU</p></div>
        <div className="card"><strong>{copy.optic}</strong><p>{overview?.optic.value?.rxPower ?? overview?.optic.reason ?? "—"}</p></div>
      </section>
      <section className="grid">
        <div className="card" style={{ gridColumn: "span 2" }}>
          <strong>{copy.online}</strong>
          {devices.filter((d) => d.online).slice(0, 6).map((d) => <p key={d.mac}>{d.name || d.hostname} · {d.ip}</p>)}
        </div>
        <div className="card" style={{ gridColumn: "span 2" }}>
          <strong>{copy.recent}</strong>
          {events.length ? events.slice(0, 6).map((e) => <p key={e.at + e.message}>{e.message}</p>) : <p className="muted">{copy.empty}</p>}
        </div>
      </section>
    </>
  );
}

function DiagnoseButton({ copy }: { copy: ReturnType<typeof t> }) {
  const [report, setReport] = useState<{ steps: { id: string; ok: boolean; detail: string }[]; failed?: string | null } | null>(null);
  return (
    <div>
      <button className="btn" onClick={() => void invoke<typeof report>("diagnose_network").then(setReport)}>{copy.check}</button>
      {report?.steps.map((s) => <p key={s.id} className={s.ok ? "ok" : "bad"}>{s.detail}</p>)}
    </div>
  );
}

function Devices({ copy, devices, setConfirm, refresh, setDevices }: {
  copy: ReturnType<typeof t>;
  devices: Device[];
  setConfirm: (c: { title: string; run: () => Promise<void> } | null) => void;
  refresh: () => Promise<void>;
  setDevices: (d: Device[]) => void;
}) {
  const [q, setQ] = useState("");
  const [tab, setTab] = useState<"list" | "map" | "blocked">("list");
  const shown = devices.filter((d) => `${d.name} ${d.hostname} ${d.ip} ${d.mac}`.toLowerCase().includes(q.toLowerCase()) && (tab !== "blocked" || d.blocked));
  return (
    <section className="card">
      <div className="row">
        <button className="chip" onClick={() => setTab("list")}>{copy.devices}</button>
        <button className="chip" onClick={() => setTab("map")}>{copy.map}</button>
        <button className="chip" onClick={() => setTab("blocked")}>{copy.blocked}</button>
        <input value={q} onChange={(e) => setQ(e.target.value)} placeholder={copy.search} />
      </div>
      {tab === "map" ? <p className="muted">{shown.map((d) => d.name || d.ip).join(" · ") || copy.empty}</p> : null}
      <table className="table">
        <thead><tr><th>Tên</th><th>IP</th><th>MAC</th><th></th></tr></thead>
        <tbody>
          {shown.map((d) => (
            <tr key={d.mac}>
              <td>{d.name || d.hostname}</td><td>{d.ip}</td><td>{d.mac}</td>
              <td className="row">
                <button className="btn" onClick={() => {
                  const name = prompt(copy.rename, d.name);
                  if (name) void invoke("set_nickname", { mac: d.mac, name }).then(refresh).then(() => invoke<Device[]>("list_devices")).then(setDevices);
                }}>{copy.rename}</button>
                <button className="btn" disabled={d.protected} onClick={() => setConfirm({
                  title: d.protected ? copy.protected : `${d.blocked ? copy.unblock : copy.block} ${d.name || d.mac}?`,
                  run: async () => {
                    await invoke("set_block", { mac: d.mac, block: !d.blocked });
                    gooeyToast.success(copy.confirm);
                    await refresh();
                    setDevices(await invoke("list_devices"));
                  },
                })}>{d.blocked ? copy.unblock : copy.block}</button>
                <button className="btn" disabled={d.protected} onClick={() => setConfirm({
                  title: `${copy.kick} ${d.name || d.mac}?`,
                  run: async () => {
                    await invoke("kick_device", { mac: d.mac });
                    gooeyToast.success(copy.kick);
                  },
                })}>{copy.kick}</button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="cards">
        {shown.map((d) => <article className="card" key={d.mac}><strong>{d.name || d.hostname}</strong><p>{d.ip}</p><p className="muted">{d.mac}</p></article>)}
      </div>
      {!shown.length ? <p className="muted">{copy.empty}</p> : null}
    </section>
  );
}

function Wifi({ copy }: { copy: ReturnType<typeof t> }) {
  const [radios, setRadios] = useState<{ ssid: string; channel?: number | null; enabled: boolean }[] | null>(null);
  const [stations, setStations] = useState<{ mac: string; rssi?: number | null }[]>([]);
  const [guest, setGuest] = useState<{ ssid: string; enabled: boolean } | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    void invoke<typeof radios>("get_wireless").then(setRadios).catch((e) => setErr(errText(e)));
    void invoke<typeof stations>("get_stations").then(setStations).catch(() => undefined);
    void invoke<typeof guest>("get_guest").then(setGuest).catch(() => undefined);
  }, []);
  if (err) return <p className="warn">{copy.unsupported}: {err}</p>;
  if (!radios) return <div className="skel" />;
  return (
    <section className="card">
      {radios.map((r) => <p key={r.ssid}>{r.ssid} · kênh {r.channel ?? "—"} · {r.enabled ? "bật" : "tắt"}</p>)}
      <p className="muted">{copy.guest}: {guest ? `${guest.ssid} ${guest.enabled ? "bật" : "tắt"}` : copy.unread}</p>
      <p className="muted">{copy.mesh}: {copy.unsupported}</p>
      {stations.map((s) => <p key={s.mac}>{s.mac} · {s.rssi ?? "—"} dBm</p>)}
      <p className="muted">{copy.writesOff}</p>
    </section>
  );
}

function TrafficPage({ copy, samples }: { copy: ReturnType<typeof t>; samples: { down: number; up: number }[] }) {
  const [hours, setHours] = useState(24);
  const [history, setHistory] = useState<{ points: { at: number; downloadMbps?: number | null; gap: boolean }[]; note?: string | null } | null>(null);
  const [ssid, setSsid] = useState<{ ssid: string; downloadMbps?: number | null; uploadMbps?: number | null }[] | string>([]);
  const [dest, setDest] = useState("");
  useEffect(() => {
    void invoke<typeof history>("get_history", { hours }).then(setHistory);
    void invoke<Exclude<typeof ssid, string>>("get_ssid_traffic").then(setSsid).catch((e) => setSsid(errText(e)));
    void invoke<{ capability: string; message?: string | null }>("get_destinations").then((d) => setDest(d.message || d.capability)).catch((e) => setDest(errText(e)));
  }, [hours]);
  return (
    <>
      <section className="card"><strong>{copy.live}</strong><Chart samples={samples} /></section>
      <section className="card">
        <div className="row">
          {[24, 168, 720].map((h) => <button key={h} className="chip" onClick={() => setHours(h)}>{h}h</button>)}
        </div>
        <p className="muted">{history?.note || copy.noHistory}</p>
        {history?.points.filter((p) => p.gap).length ? <p className="warn">{copy.gap}</p> : null}
        <Chart samples={(history?.points || []).filter((p) => !p.gap).map((p) => ({ down: p.downloadMbps ?? 0, up: 0 }))} />
      </section>
      <section className="card">
        <strong>SSID</strong>
        <p className="muted">{copy.wiredNote}</p>
        {typeof ssid === "string" ? <p className="warn">{ssid}</p> : ssid.map((row) => <p key={row.ssid}>{row.ssid}: {row.downloadMbps?.toFixed(2) ?? "—"} / {row.uploadMbps?.toFixed(2) ?? "—"} Mbps</p>)}
        <p className="muted">{copy.perDeviceWhy}</p>
      </section>
      <section className="card"><strong>{copy.destinations}</strong><p className="muted">{dest || copy.destWhy}</p></section>
    </>
  );
}

function Internet({ copy, samples }: { copy: ReturnType<typeof t>; samples: { down: number; up: number }[] }) {
  const [wan, setWan] = useState<{ ip?: string | null; dns?: string | null; gateway?: string | null; connected: boolean } | null>(null);
  const [optic, setOptic] = useState<{ link: string; rxPower: string; txPower: string } | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    void invoke<typeof wan>("get_wan").then(setWan).catch((e) => setErr(errText(e)));
    void invoke<typeof optic>("get_optic").then(setOptic).catch(() => undefined);
  }, []);
  return (
    <section className="card">
      {err ? <p className="bad">{err}</p> : null}
      <p>WAN {wan?.connected ? copy.online : copy.unread} · {wan?.ip || "—"}</p>
      <p>DNS {wan?.dns || "—"} · GW {wan?.gateway || "—"}</p>
      <p>{copy.optic}: {optic ? `${optic.link} RX ${optic.rxPower} TX ${optic.txPower}` : copy.unread}</p>
      <Chart samples={samples} />
    </section>
  );
}

function Security({ copy, devices, setConfirm, refresh }: {
  copy: ReturnType<typeof t>;
  devices: Device[];
  setConfirm: (c: { title: string; run: () => Promise<void> } | null) => void;
  refresh: () => Promise<void>;
}) {
  const [fw, setFw] = useState<{ name: string; target: string }[]>([]);
  const [ports, setPorts] = useState<{ name: string; destIp: string }[]>([]);
  const [dmz, setDmz] = useState<string | null>(null);
  const [qos, setQos] = useState<{ managedMacs: string[] } | null>(null);
  useEffect(() => {
    void invoke<typeof fw>("get_firewall").then(setFw).catch(() => undefined);
    void invoke<typeof ports>("get_port_forwards").then(setPorts).catch(() => undefined);
    void invoke<string | null>("get_dmz").then(setDmz).catch(() => undefined);
    void invoke<typeof qos>("get_qos").then(setQos).catch(() => undefined);
  }, []);
  return (
    <section className="card">
      <p>{copy.firewall}: {fw.map((r) => r.target || r.name).join(", ") || copy.unread}</p>
      <p>{copy.ports}: {ports.length ? ports.map((p) => p.name).join(", ") : copy.empty}</p>
      <p>{copy.dmz}: {dmz || copy.empty}</p>
      <p>{copy.qos}: {qos ? qos.managedMacs.join(", ") || copy.empty : copy.unsupported}</p>
      {devices.filter((d) => d.online).slice(0, 8).map((d) => (
        <button key={d.mac} className="btn" disabled={d.protected} onClick={() => setConfirm({
          title: `DSCP ${d.name || d.mac}?`,
          run: async () => {
            await invoke("set_qos", { mac: d.mac, dscp: 46, enabled: true });
            gooeyToast.success(copy.qos);
            await refresh();
          },
        })}>QoS {d.name || d.mac}</button>
      ))}
      <p className="muted">{copy.writesOff}</p>
    </section>
  );
}

function System({ copy }: { copy: ReturnType<typeof t> }) {
  const [sys, setSys] = useState<{ cpuPercent?: number | null; memoryPercent?: number | null; uptimeSecs?: number | null } | null>(null);
  const [ports, setPorts] = useState<{ port: number; link: string; speed: string }[]>([]);
  const [dhcp, setDhcp] = useState<{ ip: string; hostname: string }[]>([]);
  const [log, setLog] = useState<string[]>([]);
  useEffect(() => {
    void invoke<typeof sys>("get_system").then(setSys).catch(() => undefined);
    void invoke<typeof ports>("get_eth_ports").then(setPorts).catch(() => undefined);
    void invoke<typeof dhcp>("get_dhcp").then(setDhcp).catch(() => undefined);
    void invoke<string[]>("get_system_log").then(setLog).catch(() => undefined);
  }, []);
  return (
    <section className="card">
      <p>CPU {sys?.cpuPercent ?? "—"}% · RAM {sys?.memoryPercent ?? "—"}% · uptime {sys?.uptimeSecs ?? "—"}</p>
      <p>{copy.lan}: {ports.map((p) => `LAN${p.port} ${p.link} ${p.speed}`).join(" · ") || copy.unread}</p>
      <p>{copy.dhcp}: {dhcp.map((d) => `${d.hostname} ${d.ip}`).join(" · ") || copy.empty}</p>
      <DiagnoseButton copy={copy} />
      <pre>{log.slice(0, 12).join("\n") || copy.empty}</pre>
    </section>
  );
}

function Settings({ copy, snap, refresh }: { copy: ReturnType<typeof t>; snap: Snapshot; refresh: () => Promise<void> }) {
  const [url, setUrl] = useState(snap.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap.router.url);
  const [theme, setTheme] = useState(snap.theme || "auto");
  return (
    <section className="card" style={{ display: "grid", gap: 12 }}>
      <label>URL<input value={url} onChange={(e) => setUrl(e.target.value)} /></label>
      <label>{copy.theme}
        <select value={theme} onChange={(e) => setTheme(e.target.value)}>
          <option value="auto">Auto</option>
          <option value="light">Light</option>
          <option value="dark">Dark</option>
        </select>
      </label>
      <label>{copy.language}
        <select value={snap.language} onChange={(e) => void invoke("set_language", { language: e.target.value }).then(refresh)}>
          <option value="vi">Tiếng Việt</option>
          <option value="en">English</option>
        </select>
      </label>
      <button className="btn primary" onClick={() => void invoke("save_settings", { routerUrl: url, provider: "auto", theme }).then(refresh)}>{copy.save}</button>
      <p className="muted">{snap.localMacs.join(", ")}</p>
      <button className="btn" onClick={() => void openUrl("https://github.com/Long18/home-network-dashboard/releases")}>GitHub Releases</button>
    </section>
  );
}
