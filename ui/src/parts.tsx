import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { cacheKey, cached, isFresh, readCached, subscribeCache } from "./cache";
import { createPortal } from "react-dom";
import type { t } from "./i18n";

export type Copy = ReturnType<typeof t>;
export interface Point { at: number; down: number; up: number; gap?: boolean }

export const ICONS = {
  overview: "M4 4h7v7H4zM13 4h7v4h-7zM13 11h7v9h-7zM4 14h7v6H4z",
  unified: "M9 3h6v5H9zM3 16h6v5H3zM15 16h6v5h-6zM12 8v4M6 16v-4h12v4",
  map: "M12 7a2 2 0 100-4 2 2 0 000 4zM5 21a2 2 0 100-4 2 2 0 000 4zM19 21a2 2 0 100-4 2 2 0 000 4zM12 7v5M12 12l-6 5M12 12l6 5",
  devices: "M3 5h13v9H3zM6 18h7M9.5 14v4M18 9h3v10h-5v-3",
  traffic: "M3 17l5-6 4 4 8-9M15 6h5v5",
  blocked: "M12 3a9 9 0 100 18 9 9 0 000-18zM5.7 5.7l12.6 12.6",
  parental: "M9 11a3 3 0 100-6 3 3 0 000 6zM17 12a2.5 2.5 0 100-5M3 20c0-3.5 2.5-6 6-6s6 2.5 6 6M17 15c2.5 0 4 2 4 4.5",
  guest: "M10 11a3 3 0 100-6 3 3 0 000 6zM4 20c0-3.5 2.5-6 6-6 1.5 0 2.8.5 3.8 1.3M18 14v6M15 17h6",
  wireless: "M3 9.5a13 13 0 0118 0M6 13a8.5 8.5 0 0112 0M9 16.3a4 4 0 016 0M12 20h.01",
  wan: "M12 3a9 9 0 100 18 9 9 0 000-18zM3 12h18M12 3c3 3 3.5 6 3.5 9s-.5 6-3.5 9c-3-3-3.5-6-3.5-9s.5-6 3.5-9z",
  dhcp: "M4 5h16v5H4zM4 14h16v5H4zM8 7.5h.01M8 16.5h.01M12 7.5h5M12 16.5h5",
  firewall: "M12 3l8 3v6c0 4.5-3.3 7.7-8 9-4.7-1.3-8-4.5-8-9V6zM9 12l2 2 4-4",
  qos: "M4 6h10M18 6h2M4 12h3M11 12h9M4 18h8M16 18h4M16 4v4M9 10v4M14 16v4",
  status: "M5 20v-7M12 20V4M19 20v-11",
  mesh: "M12 9a2 2 0 100-4 2 2 0 000 4zM5 19a2 2 0 100-4 2 2 0 000 4zM19 19a2 2 0 100-4 2 2 0 000 4zM11 9l-5 6M13 9l5 6M7 17h10",
  log: "M6 3h9l4 4v14H6zM9.5 11h6M9.5 15h6",
  settings: "M12 15a3 3 0 100-6 3 3 0 000 6zM12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M18.7 5.3l-2.1 2.1M7.4 16.6l-2.1 2.1",
  cpu: "M7 7h10v10H7zM10 10h4v4h-4zM9 3v4M15 3v4M9 17v4M15 17v4M3 9h4M3 15h4M17 9h4M17 15h4",
  memory: "M3 7h18v9H3zM7 10v3M11 10v3M15 10v3M6 16v3M12 16v3M18 16v3",
  clock: "M12 3a9 9 0 100 18 9 9 0 000-18zM12 7v5l3 2",
  box: "M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9",
  optic: "M4 12h5M15 12h5M12 9a3 3 0 100 6 3 3 0 000-6zM12 3v3M12 18v3",
  alert: "M12 4l9 16H3zM12 10v4M12 17h.01",
  search: "M11 4a7 7 0 100 14 7 7 0 000-14zM20 20l-4-4",
  menu: "M4 7h16M4 12h16M4 17h16",
  left: "M15 5l-7 7 7 7",
  right: "M9 5l7 7-7 7",
  sun: "M12 8a4 4 0 100 8 4 4 0 000-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.4 1.4M17.6 17.6L19 19M19 5l-1.4 1.4M6.4 17.6L5 19",
  moon: "M20 14.5A8.5 8.5 0 019.5 4 8.5 8.5 0 1020 14.5z",
  help: "M12 3a9 9 0 100 18 9 9 0 000-18zM9.5 9.5a2.5 2.5 0 115 0c0 1.7-2.5 2-2.5 4M12 17h.01",
  logout: "M10 4H5v16h5M14 8l4 4-4 4M18 12H9",
  router: "M4 13h16v6H4zM8 16h.01M12 16h.01M8 13V6M16 13V6",
  computer: "M4 5h16v10H4zM2 19h20",
  phone: "M8 3h8v18H8zM12 18h.01",
  tv: "M3 6h18v11H3zM8 21h8",
  tablet: "M6 3h12v18H6zM12 18h.01",
  camera: "M3 7h12v10H3zM15 11l6-3v8l-6-3",
  printer: "M7 8V3h10v5M7 17H4V8h16v9h-3M7 14h10v7H7z",
  console: "M7 8h10a4 4 0 014 4v2a3 3 0 01-5.5 1.5h-7A3 3 0 013 14v-2a4 4 0 014-4zM8 10.5v3M6.5 12h3M16 12h.01",
  nas: "M5 3h14v18H5zM8 8h8M8 12h8M8 17h.01",
};
export type IconName = keyof typeof ICONS;
export const KINDS = ["computer", "phone", "tv", "tablet", "camera", "printer", "console", "nas"] as const;
export type Kind = (typeof KINDS)[number];

export function Icon({ name }: { name: IconName }) {
  return <svg className="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={ICONS[name]} /></svg>;
}

export function errText(e: unknown) {
  const raw = String(e);
  try { return JSON.parse(raw).message || raw; } catch { return raw; }
}
export function fmtUptime(secs?: number | null) {
  if (secs == null) return "—";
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
export function fmtMbps(v?: number | null, warmup?: boolean) {
  if (warmup) return "…";
  return v == null ? "—" : `${v.toFixed(1)} Mbps`;
}
/** The backend stamps events with epoch seconds; older entries may hold a date string. */
export function fmtWhen(at: string | number) {
  const n = Number(at);
  const d = new Date(Number.isFinite(n) ? n * 1000 : at);
  return Number.isNaN(d.getTime()) ? String(at) : d.toLocaleString(document.documentElement.lang, { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
}

export interface Load<T> { data: T | null; err: string; loading: boolean; reload: () => Promise<void> }
export function useLoad<T>(cmd: string, every = 0, hours?: number): Load<T> {
  const args = useMemo(() => hours === undefined ? undefined : { hours }, [hours]);
  const key = cacheKey(cmd, args);
  const initial = () => {
    const c = cached<T>(cmd, args);
    return { key, data: c ? c.data : null as T | null, err: "", loading: !c };
  };
  const [state, setState] = useState(initial);
  const alive = useRef(true);
  const load = useCallback(async (force: boolean) => {
    try {
      const data = await readCached<T>(cmd, args, force);
      if (alive.current) {
        const c = cached<T>(cmd, args);
        setState({ key: cacheKey(cmd, args), data: c ? c.data : data, err: "", loading: false });
      }
    } catch (e) {
      if (alive.current) setState((prev) => {
        const k = cacheKey(cmd, args);
        return { key: k, data: prev.key === k ? prev.data : cached<T>(cmd, args)?.data ?? null, err: errText(e), loading: false };
      });
    }
  }, [cmd, args]);
  const reload = useCallback(() => load(true), [load]);
  useEffect(() => {
    alive.current = true;
    if (!isFresh(cmd, args)) void load(false);
    else setState({ key, data: cached<T>(cmd, args)!.data, err: "", loading: false });
    const unsubscribe = subscribeCache((changed) => {
      if (changed === key && alive.current) setState({ key, data: cached<T>(cmd, args)!.data, err: "", loading: false });
    });
    const id = every ? window.setInterval(() => { if (!document.hidden) void load(false); }, every) : 0;
    return () => { alive.current = false; unsubscribe(); window.clearInterval(id); };
  }, [load, every, cmd, args, key]);
  const shown = state.key === key ? state : initial();
  return { data: shown.data, err: shown.err, loading: shown.loading, reload };
}

export function Card({ icon, title, action, note, className = "", children }: {
  icon?: IconName; title?: string; action?: ReactNode; note?: ReactNode; className?: string; children?: ReactNode;
}) {
  return (
    <section className={`card ${className}`}>
      {title ? <header className="card-head">{icon ? <span className="tile-icon"><Icon name={icon} /></span> : null}<h2>{title}</h2>{note ? <span className="card-note">{note}</span> : null}{action ? <div className="card-action">{action}</div> : null}</header> : null}
      {children}
    </section>
  );
}
export function Rows({ items }: { items: [ReactNode, ReactNode][] }) {
  return <dl className="rows">{items.map(([k, v], i) => <div key={i}><dt>{k}</dt><dd>{v === null || v === undefined || v === "" ? "—" : v}</dd></div>)}</dl>;
}
export function Badge({ tone = "", children }: { tone?: "" | "ok" | "warn" | "bad" | "info"; children: ReactNode }) {
  return <span className={`badge ${tone}`}>{children}</span>;
}
export function OnOff({ on, copy }: { on: boolean; copy: Copy }) {
  return <Badge tone={on ? "ok" : ""}>{on ? copy.active : copy.inactive}</Badge>;
}
export function Empty({ children }: { children: ReactNode }) {
  return <p className="empty">{children}</p>;
}
/** Shows a skeleton while loading, the router's own reason on failure, and the content otherwise. */
export function Loaded<T>({ load, copy, empty, children }: { load: Load<T>; copy: Copy; empty?: string; children: (data: NonNullable<T>) => ReactNode }) {
  const { data, err, loading } = load;
  if (data == null && loading) return <div className="skel-group" role="status" aria-label={copy.loading}><div className="skel" /><div className="skel" /><div className="skel" /></div>;
  if (data == null && err) return <Empty>{copy.unread}: {err}</Empty>;
  if (data == null || (Array.isArray(data) && !data.length)) return <Empty>{empty || copy.empty}</Empty>;
  return <>{children(data as NonNullable<T>)}</>;
}
export function Segments<T extends string | number>({ value, options, onChange, label }: { value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void; label: string }) {
  return <div className="segments" role="group" aria-label={label}>{options.map(([id, text]) => <button key={id} type="button" aria-pressed={value === id} className={value === id ? "active" : ""} onClick={() => onChange(id)}>{text}</button>)}</div>;
}
export function Signal({ rssi }: { rssi?: number | null }) {
  if (rssi == null) return <span className="muted">—</span>;
  const level = rssi >= -55 ? 4 : rssi >= -65 ? 3 : rssi >= -75 ? 2 : 1;
  return <span className={`signal ${level === 1 ? "warn" : ""}`}><span className="bars" aria-hidden="true">{[1, 2, 3, 4].map((n) => <i key={n} className={n <= level ? "on" : ""} />)}</span>{rssi} dBm</span>;
}

/** Rendered in <body> so page containers cannot clip or offset it. */
export function Modal({ label, onClose, wide, children }: { label: string; onClose: () => void; wide?: boolean; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    if (!box.current?.contains(document.activeElement)) box.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.stopPropagation(); close.current(); return; }
      if (e.key !== "Tab" || !box.current) return;
      const items = [...box.current.querySelectorAll<HTMLElement>("button, input, select, a[href]")].filter((n) => !n.hasAttribute("disabled"));
      if (!items.length) return;
      const first = items[0], last = items[items.length - 1];
      if (e.shiftKey && (document.activeElement === first || document.activeElement === box.current)) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    };
    document.addEventListener("keydown", onKey);
    return () => { document.removeEventListener("keydown", onKey); before?.focus?.(); };
  }, []);
  return createPortal(
    <div className="dialog-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={box} tabIndex={-1} className={`dialog ${wide ? "wide" : ""}`} role="dialog" aria-modal="true" aria-label={label}>{children}</div>
    </div>, document.body);
}

function niceMax(v: number) {
  if (v <= 1) return 1;
  const p = 10 ** Math.floor(Math.log10(v));
  return ([1, 2, 5, 10].find((n) => n * p >= v) || 10) * p;
}
export function Chart({ points, copy, tall }: { points: Point[]; copy: Copy; tall?: boolean }) {
  const [hover, setHover] = useState<number | null>(null);
  const real = points.filter((p) => !p.gap);
  if (real.length < 2) return <Empty>{real.length ? copy.warmup : copy.noHistory}</Empty>;
  const start = real[0].at, span = Math.max(1, real[real.length - 1].at - start);
  const max = niceMax(Math.max(...real.flatMap((p) => [p.down, p.up])));
  const x = (p: Point) => ((p.at - start) / span) * 100;
  const y = (v: number) => 100 - (v / max) * 100;
  // A gap ends the line, so missing time is not drawn as traffic.
  const parts: Point[][] = [[]];
  for (const p of points) { if (p.gap) parts.push([]); else parts[parts.length - 1].push(p); }
  const draw = (key: "down" | "up") => parts.filter((r) => r.length > 1).map((r, i) => {
    const line = r.map((p) => `${x(p).toFixed(2)},${y(p[key]).toFixed(2)}`).join(" ");
    return <g key={key + i} style={{ color: `var(--${key})` }}><polygon fill="currentColor" fillOpacity=".14" points={`${x(r[0])},100 ${line} ${x(r[r.length - 1])},100`} /><polyline fill="none" stroke="currentColor" strokeWidth="1.8" vectorEffect="non-scaling-stroke" points={line} /></g>;
  });
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const b = e.currentTarget.getBoundingClientRect();
    const at = start + ((e.clientX - b.left) / b.width) * span;
    let best = 0;
    real.forEach((p, i) => { if (Math.abs(p.at - at) < Math.abs(real[best].at - at)) best = i; });
    setHover(best);
  };
  const shown = hover == null ? null : real[Math.min(hover, real.length - 1)];
  return (
    <figure className={`chart ${tall ? "tall" : ""}`}>
      <figcaption><span><i className="dot down" />{copy.download}{shown ? <b>{fmtMbps(shown.down)}</b> : null}</span><span><i className="dot up" />{copy.upload}{shown ? <b>{fmtMbps(shown.up)}</b> : null}</span><span className="chart-when">{shown ? fmtWhen(shown.at) : ""}</span></figcaption>
      <div className="chart-plot" onPointerMove={move} onPointerLeave={() => setHover(null)}>
        {[1, 0.5].map((n) => <span className="chart-grid" key={n} style={{ top: `${(1 - n) * 100}%` }}><em>{max * n} Mbps</em></span>)}
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={`${copy.download} / ${copy.upload}, ${copy.peak} ${max} Mbps`}>{draw("down")}{draw("up")}</svg>
        {shown ? <span className="chart-cursor" style={{ left: `${x(shown)}%` }} /> : null}
      </div>
      <div className="chart-axis"><span>{fmtWhen(start)}</span><span>{fmtWhen(start + span)}</span></div>
    </figure>
  );
}
