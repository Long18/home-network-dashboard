import { invoke } from "../lib/backend";
import { useState } from "react";
import { change } from "../lib/actions";
import { useApp } from "../lib/app";
import { cached, invalidateCache, readCached } from "../lib/cache";
import { capOk, clientKey, errText, fmtMbps, fmtUptime, isWifi, KINDS, kindOf, known, nameOf, same, type Kind } from "../lib/format";
import { say } from "../lib/note";
import { NETWORK_ARGS, type Network, type Station } from "../lib/types";
import { useLoad } from "../lib/useLoad";
import { Button } from "./Button";
import { Facts, RowEnd, Signal, Toggle } from "./Controls";
import { Dialog } from "./Dialog";
import { Icon } from "./Icon";
import { hours } from "./ScheduleDialog";

/** One device, whichever router it is on. The main router's devices can also be disconnected or blocked. */
export function DeviceDialog({ id, onClose }: { id: string; onClose: () => void }) {
  const { copy, snap, devices, refresh, ask, plan } = useApp();
  const network = cached<Network>("get_unified_network", NETWORK_ARGS)?.data;
  const client = network?.clients.find((c) => clientKey(c) === id || same(c.mac, id));
  const device = devices.find((d) => same(d.mac, id));
  const mac = device?.mac ?? client?.mac ?? "";
  const title = device ? nameOf(device) : known(client?.name) || client?.ip || client?.mac || copy.unnamed;

  const stations = useLoad<Station[]>("get_stations");
  const filter = useLoad<{ mode?: string | null }>("get_mac_filter");
  const station = stations.data?.find((s) => same(s.mac, mac));
  const local = Boolean(snap.localMacs?.some((m) => same(m, mac)));
  const wasKind = kindOf(mac, `${title} ${device?.hostname ?? ""} ${device?.deviceType ?? ""}`);
  const wasName = known(device?.name ?? client?.name);

  const [name, setName] = useState(wasName);
  const [kind, setKind] = useState<Kind>(wasKind);
  const [safe, setSafe] = useState(Boolean(device?.protected));
  const wasWatched = snap.watched.some((m) => same(m, mac));
  const [watched, setWatched] = useState(wasWatched);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const changed = name.trim() !== wasName || kind !== wasKind || (device && !local && safe !== device.protected) || watched !== wasWatched;

  async function accept() {
    try { await invoke("accept_device", { mac }); invalidateCache(); await refresh(); void readCached("get_alerts").catch(() => undefined); }
    catch (e) { setError(errText(e)); }
  }
  async function save(close: () => void) {
    setSaving(true);
    setError("");
    try {
      if (name.trim() !== wasName) await invoke("set_nickname", { mac, name: name.trim() });
      if (device && !local && safe !== device.protected) await invoke("set_protected", { mac, on: safe });
      if (watched !== wasWatched) await invoke("set_watched", { mac, on: watched });
      if (kind !== wasKind) localStorage.setItem(`hnd-icon-${mac}`, kind);
      invalidateCache();
      await refresh();
      if (network) void readCached("get_unified_network", NETWORK_ARGS).catch(() => undefined);
      say(copy.saved);
      close();
    } catch (e) {
      setError(errText(e));
    } finally {
      setSaving(false);
    }
  }

  if (!device && !client) return null;
  const rssi = station?.rssi ?? client?.rssi;
  const online = device?.online ?? (client!.online && !client!.stale);
  const act = (what: "kick" | "block" | "unblock") => { onClose(); ask(change(what, [device!], copy, refresh)); };
  const canBlock = device && capOk(snap, "macFilter") && filter.data?.mode !== "whitelist";
  const schedule = snap.schedules[mac];
  const guarded = device?.protected && (local ? copy.thisComputer : copy.protectWhy);

  return (
    <Dialog title={title} closeLabel={copy.close} locked={saving} onClose={onClose}>
      {(close) => (
        <form className="stack" onSubmit={(e) => { e.preventDefault(); if (changed) void save(close); }}>
          <p className="quiet state">
            <span className="dot" data-status={device?.blocked ? "problem" : online ? "ok" : undefined} />
            {device?.blocked ? copy.blocked : online ? copy.onlineNow : client?.stale ? copy.stale : copy.offline}
          </p>
          {mac && snap.newcomers.some((m) => same(m, mac)) && (
            <div className="sheet-list new-device">
              <p>{copy.newcomerWhy}</p>
              <Button small strong onClick={() => void accept()}>{copy.knownDevice}</Button>
            </div>
          )}
          <div className="sheet-list">
            <Facts items={[
              [copy.connection, device?.ssid || client?.ssid || (device ? (isWifi(device) ? "Wi-Fi" : copy.wired) : client?.connection)],
              client && [copy.onRouter, network?.nodes.find((n) => n.id === client.parent)?.name],
              ["IP", client?.ips.join(", ") || device?.ip],
              ["MAC", mac],
              [copy.signal, rssi == null ? null : <Signal rssi={rssi} />, `${rssi} dBm`],
              [copy.linkRate, station?.txRate == null ? null : `↓ ${station.txRate} ↑ ${station.rxRate ?? "—"} Mbps`],
              [copy.wifiMode, station?.mode || client?.mode],
              [copy.rateNow, client?.downloadMbps == null || client.stale ? null : `↓ ${fmtMbps(client.downloadMbps)} ↑ ${fmtMbps(client.uploadMbps)}`],
              [copy.connectedFor, fmtUptime(client?.connectedSecs)],
            ]} />
          </div>
          {mac && (
            <>
              <label className="field"><span>{copy.rename}</span><input value={name} maxLength={80} placeholder={device?.hostname} onChange={(e) => setName(e.target.value)} /></label>
              <div className="kinds" role="radiogroup" aria-label={copy.iconLabel}>
                {KINDS.map((k) => (
                  <button key={k} type="button" role="radio" aria-checked={k === kind} aria-label={copy[k]} title={copy[k]} onClick={() => setKind(k)}><Icon name={k} /></button>
                ))}
              </div>
            </>
          )}
          {device && <div className="sheet-list"><Toggle name={copy.watch} about={copy.watchWhy} on={watched} onChange={setWatched} /><Toggle name={copy.protect} about={local ? copy.thisComputer : copy.protectWhy} on={local || safe} blocked={local && copy.thisComputer} onChange={setSafe} /></div>}
          {canBlock && (schedule || !guarded) && (
            <div className="sheet-list">
              <button type="button" className="row" onClick={() => { onClose(); plan(mac); }}>
                <span className="row-name">{copy.schedule}</span>
                <RowEnd action={copy.change}>{schedule ? hours(schedule, copy) : copy.none}</RowEnd>
              </button>
            </div>
          )}
          {error && <p className="problem" role="alert">{error}</p>}
          <div className="sheet-buttons">
            {device && capOk(snap, "kick") && <Button blocked={guarded || (!device.online && copy.offline)} onClick={() => act("kick")}>{copy.kick}</Button>}
            {canBlock && (
              device.blocked ? <Button onClick={() => act("unblock")}>{copy.unblock}</Button> : <Button danger blocked={guarded} onClick={() => act("block")}>{copy.block}</Button>
            )}
            {mac && <Button strong submit working={saving} blocked={!changed && copy.nothingChanged}>{copy.save}</Button>}
          </div>
        </form>
      )}
    </Dialog>
  );
}
