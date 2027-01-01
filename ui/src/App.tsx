import { invoke } from "@tauri-apps/api/core";
import { GooeyToaster } from "goey-toast";
import { AnimatePresence, motion, MotionConfig } from "motion/react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { DeviceDialog } from "./components/DeviceDialog";
import { ConfirmDialog } from "./components/Dialog";
import { Dock } from "./components/Dock";
import { ScheduleDialog } from "./components/ScheduleDialog";
import { Palette } from "./components/Palette";
import { AppContext, can, PAGES, type AppState, type Confirm, type Feature, type Page, type Section } from "./lib/app";
import { cached, clearCache, isFresh, readCached } from "./lib/cache";
import { errText, toPoints } from "./lib/format";
import { t } from "./lib/i18n";
import { MODES, setLook, useLook, type Look } from "./lib/look";
import { say, sayProblem } from "./lib/note";
import { NETWORK_ARGS, type Alert, type Device, type History, type Point, type Snapshot, type System, type Traffic, type Update } from "./lib/types";
import { Devices } from "./pages/Devices";
import { Home } from "./pages/Home";
import { Login } from "./pages/Login";
import { Network } from "./pages/Network";
import { Router } from "./pages/Router";
import { Settings } from "./pages/Settings";
import { Traffic as TrafficPage } from "./pages/Traffic";

const VIEWS: Record<Page, () => ReactNode> = { home: Home, network: Network, devices: Devices, traffic: TrafficPage, router: Router, settings: Settings };

/** Read in the background after signing in, so a page opens with its data. `null` means every router answers it. */
const PREFETCH: [Feature | null, string, Record<string, unknown>?][] = [
  [null, "get_wan"], [null, "get_optic"], [null, "get_wireless"], [null, "get_stations"],
  [null, "get_history", { hours: 24 }], [null, "get_events"], [null, "get_alerts"],
  [null, "get_unified_network", NETWORK_ARGS],
  [null, "get_eth_ports"], [null, "get_static_dhcp"], [null, "get_mac_filter"],
  [null, "get_ssid_traffic"], [null, "get_destinations"],
  [null, "get_history", { hours: 168 }], [null, "get_history", { hours: 720 }],
  [null, "get_quality", { hours: 24 }],
  ["dhcp", "get_dhcp"], ["dhcp", "get_dhcp_pools"],
  ["firewall", "get_firewall"], ["firewall", "get_port_forwards"], ["firewall", "get_dmz"], ["firewall", "get_alg"],
  ["parental", "get_parental"], ["guest", "get_guest"], ["qos", "get_qos"], ["mesh", "get_mesh"],
  [null, "get_system_log"], [null, "get_log"], [null, "app_version"], [null, "check_update"],
];

export function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [page, setPage] = useState<Page>("home");
  const [section, setSection] = useState<Section>("status");
  const [devices, setDevices] = useState<Device[]>([]);
  const [samples, setSamples] = useState<Point[]>([]);
  const [traffic, setTraffic] = useState<Traffic | null>(null);
  const [system, setSystem] = useState<System | null>(null);
  const [update, setUpdate] = useState<Update | null>(null);
  const [updating, setUpdating] = useState(false);
  const [selected, setSelected] = useState("");
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [planned, setPlanned] = useState("");
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  const main = useRef<HTMLElement>(null);
  const look = useLook();
  const copy = t(snap?.language === "en" ? "en" : "vi");

  async function refresh() {
    const next = await invoke<Snapshot>("get_snapshot");
    setSnap(next);
    setLook({ mode: MODES.includes(next.theme as Look["mode"]) ? (next.theme as Look["mode"]) : "auto" });
    document.documentElement.lang = next.language === "en" ? "en" : "vi";
    if (next.sessionExpired) sayProblem(t(next.language === "en" ? "en" : "vi").sessionExpired);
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

  const latest = useRef(snap);
  latest.current = snap;
  const session = snap?.authenticated ? `${snap.demo}|${snap.router.url}|${snap.username || ""}` : "";
  useEffect(() => {
    if (!session) {
      clearCache();
      setPage("home");
      return;
    }
    let stop = false;
    let running = false;
    const run = async (initial: boolean) => {
      if (running) return;
      running = true;
      for (const [feature, cmd, args] of PREFETCH) {
        if (stop) break;
        if ((feature && latest.current && !can(latest.current, feature)) || isFresh(cmd, args)) continue;
        // Secondary routers use short login sessions; refresh them in the background less often.
        if (!initial && (document.hidden || cmd === "get_unified_network")) continue;
        await readCached(cmd, args).catch(() => undefined);
      }
      if (!stop) setUpdate(cached<Update>("check_update")?.data ?? null);
      running = false;
    };
    // Let the first page start its own requests before filling the other pages.
    const timer = window.setTimeout(() => void run(true), 300);
    const interval = window.setInterval(() => void run(false), 120000);
    return () => {
      stop = true;
      window.clearTimeout(timer);
      window.clearInterval(interval);
      clearCache();
    };
  }, [session]);

  const blocked = useRef(false);
  blocked.current = !session || Boolean(selected || confirm);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // A dialog keeps the keyboard, including the ones a page opens by itself.
      if (!(e.metaKey || e.ctrlKey) || blocked.current || document.querySelector("dialog[open]")) return;
      const target = PAGES[Number(e.key) - 1];
      if (e.key.toLowerCase() === "k") setSearching(true);
      else if (target) go(target);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  function go(next: Page, part?: Section) {
    setPage(next);
    if (part) setSection(part);
    main.current?.scrollTo(0, 0);
  }
  const install = () => {
    setUpdating(true);
    void invoke("install_update").catch((e) => { setUpdating(false); sayProblem(e); });
  };
  const state = useMemo<AppState | null>(
    () => snap && { copy, snap, devices, samples, traffic, system, section, update, updating, refresh, go, open: setSelected, ask: setConfirm, plan: setPlanned, install },
    [copy, snap, devices, samples, traffic, system, section, update, updating],
  );
  const View = VIEWS[page];
  const waiting: Partial<Record<Page, boolean>> = { home: Boolean(cached<Alert[]>("get_alerts")?.data.length), settings: update?.newer };

  return (
    <MotionConfig reducedMotion={look.motion ? "user" : "always"}>
      <div className="drag" data-tauri-drag-region />
      <div className="frame" aria-hidden="true" />
      {busy ? (
        <main className="empty" role="status"><h1 className="title">{copy.app}</h1><div className="waiting short"><span /></div></main>
      ) : !state || !snap?.authenticated ? (
        <Login copy={copy} snap={snap} error={error} setError={setError} onDone={refresh} />
      ) : (
        <AppContext.Provider value={state}>
          <main ref={main} id="page" className="page" role="tabpanel" aria-labelledby={`tab-${page}`}>
            <AnimatePresence mode="wait">
              <motion.div key={page} className="view" exit={{ opacity: 0, scale: 0.985 }} transition={{ duration: 0.12 }}>
                <View />
              </motion.div>
            </AnimatePresence>
          </main>
          <Dock copy={copy} page={page} waiting={waiting} onPick={go} onSearch={() => setSearching(true)} />
          {searching && <Palette onClose={() => setSearching(false)} />}
          {selected && <DeviceDialog key={selected} id={selected} onClose={() => setSelected("")} />}
          {planned && <ScheduleDialog mac={planned} onClose={() => setPlanned("")} />}
          {confirm && <ConfirmDialog confirm={confirm} onClose={() => setConfirm(null)} onDone={() => { setConfirm(null); say(copy.done); }} />}
        </AppContext.Provider>
      )}
      {/* Escape belongs to the dialogs, so it does not close toasts. */}
      <GooeyToaster position="bottom-center" offset={96} elevated={false} sound={false} showTimestamp={false} showProgress={false} closeOnEscape={false} spring={look.motion} preset="smooth" />
    </MotionConfig>
  );
}
