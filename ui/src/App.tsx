import { invoke } from "@tauri-apps/api/core";
import { GooeyToaster, gooeyToast } from "goey-toast";
import { useEffect, useRef, useState } from "react";
import { cached, clearCache, invalidateCache, isFresh, readCached } from "./cache";
import { t, type Lang } from "./i18n";
import { DeviceDialog, PageBody, capOk, deviceKind, nameOf, toPoints, type Confirm, type Device, type History, type Page, type Snapshot, type System, type Traffic } from "./pages";
import { Icon, Modal, errText, fmtMbps, fmtUptime, type Copy, type IconName, type Point } from "./parts";
import { UnifiedNetwork, type FoundRouter } from "./UnifiedNetwork";

const GENERAL: Page[] = ["overview", "unified", "map", "devices", "traffic", "blocked", "parental", "guest"];
const ADVANCED: Page[] = ["wireless", "wan", "dhcp", "firewall", "qos", "status", "mesh", "log", "settings"];

type UpdateInfo = { current: string; latest?: string | null; newer: boolean };

const PREFETCH: [Page, string, Record<string, unknown>?][] = [
  ["overview", "get_wan"], ["overview", "get_optic"], ["overview", "get_wireless"],
  ["overview", "get_stations"], ["overview", "get_history", { hours: 24 }],
  ["overview", "get_events"], ["overview", "get_alerts"],
  ["unified", "get_unified_network", { force: false }],
  ["map", "get_eth_ports"], ["devices", "get_static_dhcp"], ["devices", "get_mac_filter"],
  ["traffic", "get_ssid_traffic"], ["traffic", "get_destinations"],
  ["traffic", "get_history", { hours: 168 }], ["traffic", "get_history", { hours: 720 }],
  ["dhcp", "get_dhcp"], ["dhcp", "get_dhcp_pools"],
  ["firewall", "get_firewall"], ["firewall", "get_port_forwards"], ["firewall", "get_dmz"], ["firewall", "get_alg"],
  ["parental", "get_parental"], ["guest", "get_guest"], ["qos", "get_qos"], ["mesh", "get_mesh"],
  ["log", "get_system_log"], ["log", "get_log"],
  ["settings", "app_version"], ["settings", "check_update"],
];

function applyTheme(theme: string) {
  const dark = theme === "dark" || (theme === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

export function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [page, setPage] = useState<Page>("overview");
  const [menu, setMenu] = useState(false);
  const [collapsed, setCollapsed] = useState(localStorage.getItem("hnd-rail") === "1");
  const [palette, setPalette] = useState(false);
  const [help, setHelp] = useState(false);
  const [devices, setDevices] = useState<Device[]>([]);
  const [samples, setSamples] = useState<Point[]>([]);
  const [traffic, setTraffic] = useState<Traffic | null>(null);
  const [system, setSystem] = useState<System | null>(null);
  const [selected, setSelected] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [running, setRunning] = useState(false);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updating, setUpdating] = useState(false);
  const lang: Lang = snap?.language === "en" ? "en" : "vi";
  const copy = t(lang);

  async function refresh() {
    const next = await invoke<Snapshot>("get_snapshot");
    setSnap(next);
    applyTheme(next.theme || "auto");
    document.documentElement.lang = next.language === "en" ? "en" : "vi";
    if (next.sessionExpired) gooeyToast.warning(t(next.language === "en" ? "en" : "vi").sessionExpired);
    setDevices(next.authenticated ? await invoke<Device[]>("list_devices") : []);
    if (next.authenticated) setSystem(await invoke<System>("get_system").catch(() => null));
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
    let refreshing = false;
    let readingTraffic = false;
    const poll = () => {
      if (document.hidden) return;
      if (!readingTraffic) {
        readingTraffic = true;
        void invoke<Traffic>("get_traffic").then((row) => {
          setTraffic(row);
          if (row.warmup) return;
          setSamples((prev) => [...prev.slice(-74), { at: Date.now() / 1000, down: row.downloadMbps ?? 0, up: row.uploadMbps ?? 0 }]);
        }).catch(() => undefined).finally(() => { readingTraffic = false; });
      }
      if (!refreshing) {
        refreshing = true;
        void refresh().catch(() => undefined).finally(() => { refreshing = false; });
      }
    };
    const id = window.setInterval(poll, 4000);
    document.addEventListener("visibilitychange", poll);
    void invoke<Traffic>("get_traffic").then(setTraffic).catch(() => undefined);
    void invoke<History>("get_history", { hours: 1 }).then((h) => {
      const since = Date.now() / 1000 - 600;
      const points = toPoints(h.points).filter((p) => p.at >= since);
      setSamples((prev) => (prev.length ? prev : points.slice(-75)));
    }).catch(() => undefined);
    return () => {
      window.clearInterval(id);
      document.removeEventListener("visibilitychange", poll);
    };
  }, [snap?.authenticated]);

  const visibleRef = useRef<(id: Page) => boolean>(() => true);
  const session = snap?.authenticated ? `${snap.demo}|${snap.router.url}|${snap.username || ""}` : "";
  useEffect(() => {
    if (!session) {
      clearCache();
      return;
    }
    let stop = false;
    let runningPrefetch = false;
    const run = async (initial: boolean) => {
      if (runningPrefetch) return;
      runningPrefetch = true;
      for (const [id, cmd, args] of PREFETCH) {
        if (stop) break;
        if (!visibleRef.current(id) || isFresh(cmd, args)) continue;
        // Secondary routers use short login sessions; refresh them in the background less often.
        if (!initial && (document.hidden || cmd === "get_unified_network")) continue;
        await readCached(cmd, args).catch(() => undefined);
      }
      if (!stop) setUpdate(cached<UpdateInfo>("check_update")?.data ?? null);
      runningPrefetch = false;
    };
    // Let the first page start its own requests before filling the other tabs.
    const timer = window.setTimeout(() => void run(true), 300);
    const interval = window.setInterval(() => void run(false), 120000);
    return () => {
      stop = true;
      window.clearTimeout(timer);
      window.clearInterval(interval);
      clearCache();
    };
  }, [session]);

  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === "k") { ev.preventDefault(); setPalette((v) => !v); }
      if (ev.key === "Escape") setMenu(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const visible = (id: Page) => {
    if (!snap) return true;
    const { capabilities: caps, provider, demo } = snap;
    if (id === "blocked") return capOk(snap, "macFilter");
    if (id === "parental") return caps.parental === "available" || demo;
    if (id === "guest") return capOk(snap, "guest");
    if (id === "wireless") return provider === "openwrt" || capOk(snap, "wireless");
    if (id === "dhcp") return provider === "openwrt" || capOk(snap, "dhcp");
    if (id === "firewall") return capOk(snap, "firewall") || capOk(snap, "portForward");
    if (id === "mesh") return caps.mesh === "available" || demo;
    if (id === "qos") return capOk(snap, "qosDscp") || provider === "openwrt";
    return true;
  };
  visibleRef.current = visible;

  if (busy) return <div className="login-wrap" role="status"><div className="boot"><Logo /><div className="skel" /><span className="muted">{copy.loading}…</span></div></div>;
  if (!snap?.authenticated) return <Login copy={copy} snap={snap} error={error} onDone={refresh} setError={setError} />;

  const go = (id: Page) => { setPage(id); setMenu(false); document.querySelector(".main")?.scrollTo(0, 0); };
  const dark = document.documentElement.dataset.theme === "dark";
  const navBtn = (id: Page) => visible(id) ? (
    <button key={id} className={page === id ? "active" : ""} aria-current={page === id ? "page" : undefined} title={copy[id]} onClick={() => go(id)}><Icon name={id} /><span className="nav-label">{copy[id]}</span></button>
  ) : null;
  const toggleTheme = () => {
    const next = dark ? "light" : "dark";
    applyTheme(next);
    void invoke("save_settings", { routerUrl: snap.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap.router.url, provider: "auto", theme: next }).then(refresh).catch((e) => gooeyToast.error(errText(e)));
  };
  const runConfirm = async () => {
    if (!confirm) return;
    setRunning(true);
    try { await confirm.run(); gooeyToast.success(copy.done); }
    catch (e) { gooeyToast.error(`${copy.failed}: ${errText(e instanceof Error ? e.message : e)}`); }
    finally { invalidateCache(); setRunning(false); setConfirm(null); }
  };
  const device = devices.find((d) => d.mac === selected);

  return (
    <>
      <GooeyToaster theme={dark ? "dark" : "light"} />
      <div className={`shell ${collapsed ? "collapsed" : ""}`}>
        {menu ? <button className="scrim" aria-label={copy.dismiss} onClick={() => setMenu(false)} /> : null}
        <aside className={`sidebar ${menu ? "open" : ""}`}>
          <div className="brand"><Logo /><div><strong>{copy.app}</strong><span>{snap.demo ? "Demo" : snap.router.model || snap.provider}</span></div><button className="rail" title={copy.collapse} aria-label={copy.collapse} onClick={() => { setCollapsed(!collapsed); localStorage.setItem("hnd-rail", collapsed ? "0" : "1"); }}><Icon name={collapsed ? "right" : "left"} /></button></div>
          <nav className="nav" aria-label={copy.menu}>
            <div className="nav-group"><span>{copy.general}</span></div>
            {GENERAL.map(navBtn)}
            <div className="nav-group"><span>{copy.advanced}</span></div>
            {ADVANCED.map(navBtn)}
          </nav>
          <div className="side-foot"><button title={copy.logout} onClick={() => { clearCache(); void invoke("logout").then(() => { clearCache(); return refresh(); }).catch((e) => gooeyToast.error(errText(e))); }}><Icon name="logout" /><span className="nav-label">{copy.logout}</span></button></div>
        </aside>
        <div className="workspace">
          <header className="topbar">
            <button className="iconbtn menu-btn" aria-label={copy.menu} aria-expanded={menu} onClick={() => setMenu((v) => !v)}><Icon name="menu" /></button>
            <h1>{copy[page]}</h1>
            <div className="chips">
              <span className="chip"><i className={`dot ${snap.router.reachable ? "on" : "off"}`} />{snap.router.reachable ? copy.onlineNow : copy.offline}</span>
              <span className="chip optional"><Icon name="cpu" />{system?.cpuPercent == null ? "—" : `${system.cpuPercent}%`}</span>
              <span className="chip optional"><Icon name="memory" />{system?.memoryPercent == null ? "—" : `${system.memoryPercent}%`}</span>
              <span className="chip rate">↓ {fmtMbps(traffic?.downloadMbps, traffic?.warmup)} · ↑ {fmtMbps(traffic?.uploadMbps, traffic?.warmup)}</span>
              <span className="chip optional"><Icon name="clock" />{fmtUptime(system?.uptimeSecs)}</span>
            </div>
            <button className="iconbtn" title={`${copy.search} ⌘K`} aria-label={copy.search} onClick={() => setPalette(true)}><Icon name="search" /></button>
            <button className="iconbtn" title={copy.theme} aria-label={copy.theme} onClick={toggleTheme}><Icon name={dark ? "sun" : "moon"} /></button>
            <button className="iconbtn help-btn" title={copy.help} aria-label={copy.help} onClick={() => setHelp(true)}><Icon name="help" /></button>
          </header>
          <main className="main">
            <div className="page" key={page}>
              {error ? <p className="notice bad" role="alert">{error}</p> : null}
              {update?.newer && page !== "settings" ? <div className="notice update-notice" role="status">
                <span>{copy.updateAvailable} {update.latest}</span>
                <button className="btn small primary" disabled={updating} onClick={() => {
                  setUpdating(true);
                  void invoke("install_update").catch((e) => { setUpdating(false); gooeyToast.error(errText(e)); });
                }}>{updating ? copy.updating : copy.installUpdate}</button>
              </div> : null}
              {page === "unified" ? <UnifiedNetwork en={lang === "en"} demo={snap.demo} traffic={traffic} />
                : <PageBody page={page} copy={copy} snap={snap} devices={devices} samples={samples} traffic={traffic} system={system} setConfirm={setConfirm} refresh={refresh} setPage={go} setSelected={setSelected} />}
            </div>
          </main>
          <nav className="bottom" aria-label={copy.menu}>
            {(["overview", "unified", "devices", "traffic"] as const).map((id) => <button key={id} className={page === id ? "active" : ""} aria-current={page === id ? "page" : undefined} onClick={() => go(id)}><Icon name={id} /><span>{id === "unified" ? copy.network : copy[id]}</span></button>)}
            <button className={menu ? "active" : ""} aria-expanded={menu} onClick={() => setMenu(true)}><Icon name="menu" /><span>{copy.more}</span></button>
          </nav>
        </div>
      </div>
      {palette ? <Palette copy={copy} devices={devices} pages={[...GENERAL, ...ADVANCED].filter(visible)} close={() => setPalette(false)} go={go} select={setSelected} /> : null}
      {help ? <Modal label={copy.help} onClose={() => setHelp(false)}><h2>{copy.help}</h2><p className="muted">{copy.helpBody}</p><div className="dialog-foot"><button className="btn" onClick={() => setHelp(false)}>{copy.close}</button></div></Modal> : null}
      {device ? <DeviceDialog key={device.mac} copy={copy} snap={snap} device={device} close={() => setSelected("")} refresh={refresh} setConfirm={setConfirm} /> : null}
      {confirm ? <Modal label={confirm.title} onClose={() => { if (!running) setConfirm(null); }}>
        <h2>{confirm.title}</h2>{confirm.body ? <p className="muted">{confirm.body}</p> : null}
        <div className="dialog-foot"><button className="btn" disabled={running} onClick={() => setConfirm(null)}>{copy.cancel}</button><button className={`btn ${confirm.danger ? "danger solid" : "primary"}`} disabled={running} onClick={() => void runConfirm()}>{running ? `${copy.loading}…` : copy.confirm}</button></div>
      </Modal> : null}
    </>
  );
}

function Logo() { return <span className="logo"><Icon name="wireless" /></span>; }

function Palette({ copy, devices, pages, close, go, select }: { copy: Copy; devices: Device[]; pages: Page[]; close: () => void; go: (p: Page) => void; select: (mac: string) => void }) {
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const q = query.trim().toLowerCase();
  const items: { key: string; icon: IconName; label: string; sub?: string; run: () => void }[] = [
    ...pages.filter((id) => copy[id].toLowerCase().includes(q)).map((id) => ({ key: id, icon: id, label: copy[id], run: () => go(id) })),
    ...(q ? devices.filter((d) => `${nameOf(d)} ${d.ip} ${d.mac}`.toLowerCase().includes(q)).slice(0, 12).map((d) => ({ key: d.mac, icon: deviceKind(d), label: nameOf(d), sub: d.ip, run: () => select(d.mac) })) : []),
  ];
  const pick = (i: number) => { const item = items[i]; if (item) { close(); item.run(); } };
  return (
    <Modal label={copy.search} onClose={close}>
      <label className="search"><Icon name="search" /><input autoFocus value={query} placeholder={copy.search} aria-label={copy.search} onChange={(e) => { setQuery(e.target.value); setAt(0); }} onKeyDown={(e) => {
        if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); setAt((v) => Math.max(0, Math.min(items.length - 1, v + (e.key === "ArrowDown" ? 1 : -1)))); }
        if (e.key === "Enter" && !e.nativeEvent.isComposing) { e.preventDefault(); pick(at); }
      }} /></label>
      <div className="palette-list">{items.map((item, i) => <button key={item.key} ref={(n) => { if (i === at) n?.scrollIntoView({ block: "nearest" }); }} className={i === at ? "active" : ""} onClick={() => pick(i)}><Icon name={item.icon} /><span>{item.label}</span>{item.sub ? <small>{item.sub}</small> : null}</button>)}{items.length ? null : <p className="empty">{copy.empty}</p>}</div>
    </Modal>
  );
}

function Login({ copy, snap, error, onDone, setError }: { copy: Copy; snap: Snapshot | null; error: string; onDone: () => Promise<void>; setError: (v: string) => void }) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [remember, setRemember] = useState(true);
  const [busy, setBusy] = useState(false);
  const [found, setFound] = useState<FoundRouter[]>([]);
  const [scanning, setScanning] = useState(false);
  const en = snap?.language === "en";
  const l = (vi: string, english: string) => en ? english : vi;
  const left = snap?.lock ? Math.max(0, (snap.lock.lockAfter || 3) - (snap.lock.loginTimes || 0)) : null;
  const started = useRef(false);
  const chosen = useRef("");

  async function choose(url: string) {
    await invoke("select_main_router", { url });
    chosen.current = url;
    await onDone();
  }

  async function scan() {
    setScanning(true);
    try {
      const rows = await invoke<FoundRouter[]>("scan_main_routers");
      setFound(rows);
      if (rows.length && !rows.some((r) => r.url === snap?.router.url && snap?.router.reachable)) {
        if (!snap?.router.reachable) {
          await choose(rows[0].url);
          setError("");
        }
      }
    } catch (e) {
      setError(errText(e));
    } finally {
      setScanning(false);
    }
  }

  useEffect(() => {
    void invoke<string | null>("saved_username").then((name) => { if (name) setUsername(name); }).catch(() => undefined);
    if (started.current) return;
    started.current = true;
    void invoke<Snapshot>("restore_session").then(async () => {
      await onDone();
      const next = await invoke<Snapshot>("get_snapshot");
      if (!next.authenticated && !next.router.reachable) await scan();
    }).catch(() => undefined);
  }, []);

  async function attempt(run: () => Promise<unknown>) {
    setBusy(true); setError("");
    try { await run(); await onDone(); }
    catch (e) {
      await onDone().catch(() => undefined);
      setError(errText(e));
      if (String(e).includes('"KEYCHAIN"')) window.setTimeout(() => gooeyToast.error(errText(e)), 300);
    } finally { setBusy(false); }
  }
  const enter = (demo: string | null) => attempt(async () => {
    if (!demo && chosen.current) await invoke("select_main_router", { url: chosen.current });
    else await invoke("detect_router", { demo });
    clearCache();
    await invoke("login", { username: demo ? "demo" : username, password: demo ? "demo" : password, remember: demo ? false : remember });
    setPassword("");
  });
  return (
    <div className="login-wrap">
      <div className="card login">
        <header><Logo /><h1>{copy.app}</h1><p className="muted">{copy.signIn}</p></header>
        <div className="login-router"><i className={`dot ${snap?.router.reachable ? "on" : "off"}`} /><span className="ellipsis">{scanning ? l("Đang quét router…", "Scanning for routers…") : `${snap?.router.model || snap?.router.provider || "—"} · ${snap?.router.url || "—"}`}</span><button className="btn small ghost" disabled={busy || scanning} onClick={() => void scan()}>{copy.detect}</button></div>
        {found.length > 1 || (found.length === 1 && found[0].url !== snap?.router.url) ? <label className="field">{l("Router tìm thấy", "Discovered routers")}
          <select value={found.some((r) => r.url === snap?.router.url) ? snap?.router.url : ""} disabled={busy || scanning} onChange={(e) => { const url = e.target.value; if (url) void attempt(() => choose(url)); }}>
            {!found.some((r) => r.url === snap?.router.url) ? <option value="">{l("Chọn router", "Choose a router")}</option> : null}
            {found.map((r) => <option key={r.url} value={r.url}>{r.name} · {r.ip}</option>)}
          </select>
        </label> : null}
        {snap?.lock?.lockLeft ? <p className="notice bad">{copy.lockedFor} {snap.lock.lockLeft}s.</p> : null}
        {left != null && (snap?.lock?.loginTimes || 0) > 0 ? <p className="notice warn">{left} {copy.attempts}</p> : null}
        {error ? <p className="notice bad" role="alert">{error}</p> : null}
        <form onSubmit={(e) => { e.preventDefault(); void enter(null); }}>
          <label className="field">{copy.username}<input required value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" autoCapitalize="none" /></label>
          <label className="field">{copy.password}<input required type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" /></label>
          <label className="checkline"><input className="check" type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} /><span>{l("Lưu mật khẩu", "Save password")}<small>{l("Tự đăng nhập khi mở app. Mật khẩu được lưu trong keychain của hệ điều hành.", "Sign in automatically when the app opens. The password is stored in the OS keychain.")}</small></span></label>
          <button className="btn primary" type="submit" disabled={busy || scanning || Boolean(snap?.lock?.lockLeft)}>{busy ? `${copy.loading}…` : copy.login}</button>
        </form>
        <footer><span className="muted">{copy.tryDemo}</span><div className="row"><button className="btn small" disabled={busy || scanning} onClick={() => void enter("huawei")}>{copy.demoHuawei}</button><button className="btn small" disabled={busy || scanning} onClick={() => void enter("openwrt")}>{copy.demoOpenwrt}</button></div></footer>
      </div>
    </div>
  );
}
