import { invoke } from "@tauri-apps/api/core";
import { motion } from "motion/react";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "../components/Button";
import { Card } from "../components/Card";
import { Choice, Search, Signal } from "../components/Controls";
import { Icon } from "../components/Icon";
import { RouterDialog, roleOf, statusOf } from "../components/RouterDialog";
import { RouterForm } from "../components/RouterForm";
import { Title } from "../components/Title";
import { useApp } from "../lib/app";
import { putCache } from "../lib/cache";
import { clientKey, errText, fmtMbps, has, kindOf, WEAK } from "../lib/format";
import { useLook } from "../lib/look";
import { say } from "../lib/note";
import { NETWORK_ARGS, type Client, type Network as Data, type RouterConfig, type RouterNode } from "../lib/types";
import { REFRESH, useLoad } from "../lib/useLoad";

const wireless = (connection: string) => /hz|wifi|wi-fi|wlan|ssid|[25]\s*g/i.test(connection);
const here = (c: Client) => c.online && !c.stale;

/** Every router, mesh point and device, drawn from the internet down. */
export function Network() {
  const { copy, snap, ask, open } = useApp();
  const { autoRefresh } = useLook();
  const load = useLoad<Data>("get_unified_network", autoRefresh ? REFRESH : 0, NETWORK_ARGS);
  const [reading, setReading] = useState(false);
  const [scope, setScope] = useState<"online" | "all">("online");
  const [query, setQuery] = useState("");
  const [closed, setClosed] = useState<string[]>([]);
  const [picked, setPicked] = useState("");
  /** `null` adds a router, a config edits it. */
  const [form, setForm] = useState<RouterConfig | null | undefined>();

  const data = load.data;
  const nodes = data?.nodes ?? [];
  const clients = data?.clients ?? [];
  const online = clients.filter(here);
  const weak = online.filter((c) => c.rssi != null && c.rssi <= WEAK);
  const shown = clients.filter((c) => (scope === "all" || here(c)) && has(`${c.name} ${c.ips.join(" ")} ${c.mac} ${c.ssid}`, query));
  const main = nodes.find((n) => n.id === "main");
  const node = nodes.find((n) => n.id === picked);
  const nameOf = (c: Client) => c.name || c.ip || c.mac || copy.unnamed;

  const refresh = async () => {
    setReading(true);
    try { putCache("get_unified_network", await invoke<Data>("get_unified_network", { force: true }), NETWORK_ARGS); }
    catch (e) { say(errText(e), true); }
    finally { setReading(false); }
  };
  const askRemove = (config: RouterConfig) => {
    setPicked("");
    ask({
      title: `${copy.remove} ${config.name}?`, body: copy.removeWhy, danger: true,
      run: async () => putCache("get_unified_network", await invoke<Data>("remove_secondary_router", { id: config.id }), NETWORK_ARGS),
    });
  };

  const warnings: { key: string; text: string; end?: ReactNode; run: () => void }[] = [];
  for (const n of nodes) {
    const show = () => setPicked(n.id);
    if (n.status !== "online" && n.error) warnings.push({ key: n.id, text: `${n.name}: ${n.error}`, run: show });
    if (n.status !== "online") continue;
    for (const p of n.ports) {
      if (p.up && /^10\s/.test(p.speed)) warnings.push({ key: `${n.id}-${p.name}`, text: `${n.name} · ${p.name}`, end: p.speed, run: show });
      if (p.errors) warnings.push({ key: `${n.id}-${p.name}-errors`, text: `${n.name} · ${p.name}`, end: `${p.errors} ${copy.errors}`, run: show });
    }
  }
  for (const c of weak) warnings.push({ key: clientKey(c), text: nameOf(c), end: <Signal rssi={c.rssi!} />, run: () => open(clientKey(c)) });

  function branch(n: RouterNode, above: string[]): ReactNode {
    if (above.includes(n.id)) return null;
    const rows = shown.filter((c) => c.parent === n.id);
    const below = nodes.filter((c) => c.parent === n.id);
    const folded = closed.includes(n.id) && !query;
    const count = online.filter((c) => c.parent === n.id).length;
    const live = n.status === "online";
    return (
      <div className="branch" key={n.id}>
        <section className="node" data-node={n.id} data-live={live}>
          <button type="button" className="node-head" onClick={() => setPicked(n.id)}>
            <Icon name="router" size={24} />
            <strong>{n.name}</strong>
            <span><i className="dot" data-status={live ? "ok" : "problem"} /> {live ? roleOf(n, copy) : statusOf(n, copy)} · {n.ip || "—"}</span>
            <small>{[n.connection, n.linkSpeed, n.rssi != null && `${n.rssi} dBm`, n.downloadMbps != null && `↓ ${fmtMbps(n.downloadMbps)}`, n.kind === "ping" && n.latencyMs != null && `${n.latencyMs} ms`].filter(Boolean).join(" · ")}</small>
          </button>
          {!folded && rows.length > 0 && (
            <div className="node-clients">
              {rows.map((c) => (
                <button type="button" key={clientKey(c)} className="client" data-live={here(c)} onClick={() => open(clientKey(c))}>
                  <Icon name={kindOf(c.mac, c.name)} size={18} />
                  <span><strong>{nameOf(c)}</strong><small>{c.stale ? copy.stale : !c.online ? copy.offline : c.rssi != null ? <Signal rssi={c.rssi} /> : c.connection || c.ip}</small>{here(c) && c.downloadMbps != null && <small>↓ {fmtMbps(c.downloadMbps)}</small>}</span>
                </button>
              ))}
            </div>
          )}
          {count > 0 && !query && (
            <button type="button" className="text-button" aria-expanded={!folded} onClick={() => setClosed((v) => folded ? v.filter((id) => id !== n.id) : [...v, n.id])}>
              {folded ? `${copy.show} ${count} ${copy.allOf}` : copy.fold}
            </button>
          )}
        </section>
        {below.length > 0 && <div className="branches">{below.map((c) => branch(c, [...above, n.id]))}</div>}
      </div>
    );
  }

  return (
    <div className="column wide">
      <header className="head">
        <Title text={copy.network} />
        {data && <p className="quiet">{nodes.filter((n) => n.status === "online").length}/{nodes.length} router · {online.length} {copy.allOf}</p>}
        <div className="head-row">
          <Button working={reading || (load.loading && !data)} onClick={() => void refresh()}>{copy.refresh}</Button>
          <Button strong blocked={snap.demo ? copy.demoOnly : !data && copy.loading} onClick={() => setForm(null)}>{copy.addRouter}</Button>
        </div>
        {clients.length > 0 && (
          <div className="head-row">
            <Search value={query} onChange={setQuery} label={copy.searchDevice} />
            <Choice label={copy.state} value={scope} onChange={setScope} options={[["online", copy.filterOnline], ["all", copy.filterAll]]} />
          </div>
        )}
      </header>

      {load.err && <p className="problem" role="alert">{load.err}</p>}
      {!data && load.loading && <div className="waiting tall" role="status" aria-label={copy.loading}><span /><span /></div>}
      {main && data && (
        <motion.div initial={{ opacity: 0, y: 24 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.5, ease: [0.2, 0.9, 0.3, 1] }}>
          <Map data={data} redraw={`${scope}|${query}|${closed.join()}`}>
            <span className="internet" data-node="internet"><Icon name="internet" /> Internet</span>
            {branch(main, [])}
          </Map>
        </motion.div>
      )}
      {query && !shown.length && <p className="none">{copy.noDevices}</p>}

      {warnings.length > 0 && (
        <Card title={copy.attention} note={String(warnings.length)} order={1} className="list narrow">
          <ul>
            {warnings.map((w) => (
              <li key={w.key}>
                <button type="button" className="row" onClick={w.run}><span className="dot" data-status="problem" /><span className="row-name">{w.text}</span><span className="row-end">{w.end}</span></button>
              </li>
            ))}
          </ul>
        </Card>
      )}

      {node && data && <RouterDialog node={node} network={data} onClose={() => setPicked("")} onEdit={(c) => { setPicked(""); setForm(c); }} onRemove={askRemove} />}
      {form !== undefined && data && <RouterForm config={form} network={data} onClose={() => setForm(undefined)} />}
    </div>
  );
}

interface Line { id: string; d: string; kind: string }

/** Draws the links behind the nodes. Each line runs from the bottom of a router to the top of the one below it. */
function Map({ data, redraw, children }: { data: Data; redraw: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [lines, setLines] = useState<Line[]>([]);

  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const draw = () => {
      const frame = el.getBoundingClientRect();
      const at = new globalThis.Map([...el.querySelectorAll<HTMLElement>("[data-node]")].map((n) => [n.dataset.node!, n.getBoundingClientRect()]));
      const next: Line[] = [];
      for (const n of data.nodes) {
        const from = at.get(n.parent || "internet"), to = at.get(n.id);
        if (!from || !to) continue;
        const x1 = from.left + from.width / 2 - frame.left, y1 = from.bottom - frame.top;
        const x2 = to.left + to.width / 2 - frame.left, y2 = to.top - frame.top;
        const mid = (y1 + y2) / 2;
        // On a narrow window the routers stack, so a line goes around the ones in between.
        const inTheWay = [...at].some(([id, r]) => id !== n.id && id !== n.parent && r.top >= from.bottom && r.bottom <= to.top && r.left <= to.left + to.width / 2 && r.right >= to.left + to.width / 2);
        const side = to.left - frame.left - 8, beside = to.top + 24 - frame.top;
        const d = inTheWay ? `M ${x1} ${y1} V ${y1 + 10} H ${side} V ${beside} H ${to.left - frame.left}` : `M ${x1} ${y1} C ${x1} ${mid}, ${x2} ${mid}, ${x2} ${y2}`;
        next.push({ id: n.id, d, kind: n.status !== "online" ? "down" : wireless(n.connection) ? "air" : "wire" });
      }
      setLines(next);
    };
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(el);
    el.querySelectorAll("[data-node]").forEach((n) => observer.observe(n));
    return () => observer.disconnect();
  }, [data, redraw]);

  return (
    <div className="map" ref={box}>
      <svg className="map-lines" aria-hidden="true">{lines.map((l) => <path key={l.id} d={l.d} data-kind={l.kind} />)}</svg>
      {children}
    </div>
  );
}
