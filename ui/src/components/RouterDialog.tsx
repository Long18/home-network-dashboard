import { useApp } from "../lib/app";
import { fmtBytes, fmtMbps, fmtUptime } from "../lib/format";
import type { Network, RouterConfig, RouterNode } from "../lib/types";
import { Button } from "./Button";
import { Chart } from "./Chart";
import { Facts, Signal } from "./Controls";
import { Dialog } from "./Dialog";

interface Props { node: RouterNode; network: Network; onClose: () => void; onEdit: (config: RouterConfig) => void; onRemove: (config: RouterConfig) => void }

/** Everything one router or mesh point reports about itself. */
export function RouterDialog({ node, network, onClose, onEdit, onRemove }: Props) {
  const { copy, go } = useApp();
  const config = network.routers.find((r) => r.id === node.id && r.id === node.source);
  const live = node.status === "online";
  const warnings: Record<string, string> = { ping: copy.warnPing, logout: copy.warnLogout, keychain: copy.warnKeychain };
  // The samples have no time of their own, only an order.
  const history = node.history.map((h, at) => ({ at, ...h }));
  return (
    <Dialog title={node.name} closeLabel={copy.close} onClose={onClose}>
      {(close) => (
        <>
          <p className="quiet state"><span className="dot" data-status={live ? "ok" : "problem"} />{statusOf(node, copy)} · {roleOf(node, copy)}</p>
          {node.error && <p className="problem">{node.error}</p>}
          {[...new Set(node.warnings)].map((w) => <p className="quiet" key={w}>{warnings[w] ?? `${copy.unread}: ${w}`}</p>)}
          <div className="sheet-list">
            <Facts items={[
              ["IP", node.ip], ["MAC", node.mac], ["Model", node.model], ["Firmware", node.firmware],
              node.parent !== "" && [copy.uplink, [network.nodes.find((n) => n.id === node.parent)?.name, node.connection, node.linkSpeed].filter(Boolean).join(" · ")],
              [copy.signal, node.rssi == null ? null : <Signal rssi={node.rssi} />, `${node.rssi} dBm`],
              ["Ping", live && node.latencyMs != null ? `${node.latencyMs} ms` : null],
              ["CPU", node.cpu], ["RAM", node.memory == null ? null : `${node.memory}%`],
              [copy.uptime, fmtUptime(node.uptime)],
              [copy.updated, node.updatedAt ? new Date(node.updatedAt * 1000).toLocaleTimeString(document.documentElement.lang) : null],
            ]} />
          </div>
          {history.length > 1 && <Chart points={history} plain />}
          {node.ports.length > 0 && (
            <div className="sheet-list">
              <h3>{copy.ports}</h3>
              <Facts items={node.ports.map((p) => [p.name, !p.up ? copy.noLink : [p.speed, live && p.downMbps != null && `↓ ${fmtMbps(p.downMbps)} ↑ ${fmtMbps(p.upMbps)}`, p.downBytes != null && `${fmtBytes(p.downBytes)} / ${fmtBytes(p.upBytes)}`, p.errors ? `${p.errors} ${copy.errors}` : ""].filter(Boolean).join(" · ")] as const)} />
            </div>
          )}
          {node.wireless.some((w) => w.enabled) && (
            <div className="sheet-list">
              <h3>Wi-Fi</h3>
              <Facts items={node.wireless.filter((w) => w.enabled).map((w) => [w.ssid, [w.band, w.channel != null && `${copy.channel} ${w.channel}`].filter(Boolean).join(" · ")] as const)} />
            </div>
          )}
          {node.role === "agent" && <p className="quiet">{copy.viaController}</p>}
          <div className="sheet-buttons">
            {config && <Button danger onClick={() => onRemove(config)}>{copy.remove}</Button>}
            {config && <Button strong onClick={() => onEdit(config)}>{copy.editRouter}</Button>}
            {node.id === "main" && <Button strong onClick={() => { onClose(); go("router"); }}>{copy.openRouter}</Button>}
            {!config && node.id !== "main" && <Button strong onClick={close}>{copy.close}</Button>}
          </div>
        </>
      )}
    </Dialog>
  );
}

type Copy = ReturnType<typeof useApp>["copy"];
export function statusOf(n: RouterNode, copy: Copy) {
  const words: Record<string, string> = { online: copy.onlineNow, offline: copy.unreachable, stale: copy.stale, paused: copy.needsLogin, unknown: copy.notRead };
  return words[n.status] ?? n.status;
}
export function roleOf(n: RouterNode, copy: Copy) {
  const words: Record<string, string> = { main: copy.mainRouter, controller: "Mesh Controller", agent: "Mesh Agent", secondary: n.kind === "ping" ? copy.pingOnly : copy.secondRouter };
  return words[n.role] ?? n.kind;
}
