import { useState } from "react";
import { Button } from "../components/Button";
import { Card } from "../components/Card";
import { Choice, Search, Signal } from "../components/Controls";
import { Icon } from "../components/Icon";
import { hours } from "../components/ScheduleDialog";
import { Title } from "../components/Title";
import { change } from "../lib/actions";
import { can, useApp } from "../lib/app";
import { capOk, deviceKind, has, isWifi, nameOf, rssiOf, same } from "../lib/format";
import type { Device, Station } from "../lib/types";
import { REFRESH, useLoad } from "../lib/useLoad";

type Scope = "online" | "offline" | "all" | "blocked";

/** The main router's devices, grouped by how they connect. Select many to disconnect or block them together. */
export function Devices() {
  const { copy, snap, devices, refresh, open, ask, plan } = useApp();
  const planned = Object.entries(snap.schedules);
  const [scope, setScope] = useState<Scope>("online");
  const [query, setQuery] = useState("");
  /** `null` while rows open a device, a list while they are being selected. */
  const [picked, setPicked] = useState<string[] | null>(null);
  const stations = useLoad<Station[]>("get_stations", REFRESH);
  const filter = useLoad<{ mode?: string | null }>("get_mac_filter");

  const inScope: Record<Scope, (d: Device) => boolean> = { online: (d) => d.online, offline: (d) => !d.online, all: () => true, blocked: (d) => d.blocked };
  const scopes: Scope[] = can(snap, "macFilter") ? ["online", "offline", "all", "blocked"] : ["online", "offline", "all"];
  const words: Record<Scope, string> = { online: copy.filterOnline, offline: copy.filterOffline, all: copy.filterAll, blocked: copy.blocked };
  const shown = devices
    .filter((d) => inScope[scope](d) && has(`${d.name} ${d.hostname} ${d.ip} ${d.mac} ${d.ssid ?? ""}`, query))
    .sort((a, b) => Number(b.online) - Number(a.online) || nameOf(a).localeCompare(nameOf(b)));
  const groupOf = (d: Device) => d.ssid || (isWifi(d) ? "Wi-Fi" : copy.wired);
  const groups = [...new Set(shown.map(groupOf))].map((name) => ({ name, rows: shown.filter((d) => groupOf(d) === name) }));

  const free = shown.filter((d) => !d.protected);
  const chosen = free.filter((d) => picked?.includes(d.mac));
  const allowlist = filter.data?.mode === "whitelist";
  const canBlock = capOk(snap, "macFilter") && !allowlist;
  const canKick = capOk(snap, "kick");
  const run = (kind: "block" | "unblock" | "kick", rows: Device[]) => {
    const c = change(kind, rows, copy, refresh);
    ask({ ...c, run: async () => { await c.run(); setPicked(null); } });
  };
  const toKick = chosen.filter((d) => d.online), toBlock = chosen.filter((d) => !d.blocked), toFree = chosen.filter((d) => d.blocked);
  const pick = (mac: string) => setPicked((v) => v?.includes(mac) ? v.filter((m) => m !== mac) : [...(v ?? []), mac]);

  return (
    <div className="column">
      <header className="head">
        <Title text={copy.devices} />
        <div className="head-row">
          <Search value={query} onChange={setQuery} label={copy.searchDevice} />
          {(canKick || canBlock) && <Button onClick={() => setPicked(picked ? null : [])}>{picked ? copy.stopPicking : copy.pickMany}</Button>}
        </div>
        <Choice label={copy.state} value={scope} onChange={setScope} options={scopes.map((id) => [id, `${words[id]} ${devices.filter(inScope[id]).length}`] as const)} />
        {picked && (
          <div className="head-row" role="group" aria-label={copy.pickMany}>
            <button type="button" className="text-button" onClick={() => setPicked(chosen.length === free.length ? [] : free.map((d) => d.mac))}>{chosen.length === free.length && free.length ? copy.clear : copy.selectAll}</button>
            {canKick && <Button small blocked={!toKick.length && copy.pickFirst} onClick={() => run("kick", toKick)}>{copy.kick} {toKick.length || ""}</Button>}
            {canBlock && (toBlock.length > 0 || !toFree.length) && <Button small danger blocked={!toBlock.length && copy.pickFirst} onClick={() => run("block", toBlock)}>{copy.block} {toBlock.length || ""}</Button>}
            {canBlock && toFree.length > 0 && <Button small onClick={() => run("unblock", toFree)}>{copy.unblock} {toFree.length}</Button>}
          </div>
        )}
        {allowlist && <p className="quiet">{copy.allowlist}</p>}
      </header>

      {groups.map((g, i) => (
        <Card key={g.name} title={g.name} note={String(g.rows.length)} order={i} className="list">
          <ul>
            {g.rows.map((d) => {
              const rssi = d.online ? rssiOf(stations.data, d.mac) : null;
              const on = Boolean(picked?.includes(d.mac)) && !d.protected;
              return (
                <li key={d.mac}>
                  <button
                    type="button"
                    className="row"
                    {...(picked && { role: "checkbox", "aria-checked": on })}
                    aria-disabled={Boolean(picked && d.protected)}
                    title={picked && d.protected ? copy.protectWhy : undefined}
                    data-active={on}
                    onClick={() => { if (!picked) open(d.mac); else if (!d.protected) pick(d.mac); }}
                  >
                    {picked ? <span className="tick" /> : <span className="dot" data-status={d.blocked ? "problem" : d.online ? "ok" : undefined} />}
                    <Icon name={deviceKind(d)} size={18} />
                    <span className="row-name">{nameOf(d)}</span>
                    {snap.watched.some((m) => same(m, d.mac)) && <Icon name="watched" size={15} />}
                    {nameOf(d) !== d.ip && <code>{d.ip}</code>}
                    <span className="row-end">{d.blocked ? copy.blocked : !d.online ? copy.offline : rssi != null ? <Signal rssi={rssi} /> : copy.onlineNow}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        </Card>
      ))}
      {planned.length > 0 && (
        <Card title={copy.schedule} note={String(planned.length)} order={groups.length} className="list">
          <ul>
            {planned.map(([mac, s]) => {
              const d = devices.find((x) => same(x.mac, mac));
              return (
                <li key={mac}>
                  <button type="button" className="row" onClick={() => plan(mac)}>
                    <span className="dot" data-status={s.hold === "blocked" ? "problem" : undefined} />
                    <span className="row-name">{d ? nameOf(d) : mac}</span>
                    <span className="row-end">{hours(s, copy)}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        </Card>
      )}
      {!shown.length && <p className="none">{scope === "blocked" && !query ? copy.noBlocked : copy.noDevices}</p>}
    </div>
  );
}
