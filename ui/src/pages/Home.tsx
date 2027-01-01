import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { Backdrop } from "../components/Backdrop";
import { Button } from "../components/Button";
import { Card } from "../components/Card";
import { Signal } from "../components/Controls";
import { Dialog } from "../components/Dialog";
import { Icon } from "../components/Icon";
import { Meter } from "../components/Meter";
import { Title } from "../components/Title";
import { useApp } from "../lib/app";
import { deviceKind, errText, fmtMbps, fmtUptime, fmtWhen, nameOf, rssiOf, WEAK, withNames } from "../lib/format";
import type { Alert, NetEvent, Optic, Station, Wan } from "../lib/types";
import { REFRESH, useLoad } from "../lib/useLoad";

const SHOWN = 3;

export function Home() {
  const { copy, snap, devices, traffic, system, update, go, open } = useApp();
  const [checking, setChecking] = useState(false);
  const wan = useLoad<Wan>("get_wan", REFRESH);
  const optic = useLoad<Optic>("get_optic", REFRESH);
  const stations = useLoad<Station[]>("get_stations", REFRESH);
  const alerts = useLoad<Alert[]>("get_alerts", REFRESH);
  const events = useLoad<NetEvent[]>("get_events", REFRESH);

  const online = devices.filter((d) => d.online);
  const rssi = (mac: string) => rssiOf(stations.data, mac);
  // The weakest signal first: those are the devices worth opening.
  const first = [...online].sort((a, b) => (rssi(a.mac) ?? 0) - (rssi(b.mac) ?? 0)).slice(0, SHOWN);
  const problems = (alerts.data ?? []).filter((a, i, all) => all.findIndex((b) => b.message === a.message) === i);
  const news = problems.length ? problems.map((a) => ({ text: a.message, when: "", mac: a.mac })) : (events.data ?? []).map((e) => ({ text: e.message, when: fmtWhen(e.at), mac: null }));
  const down = traffic?.warmup ? null : traffic?.downloadMbps;
  const connected = wan.data ? wan.data.connected : snap.router.reachable;

  const lines = [
    ...devices.map((d) => `${nameOf(d).toLowerCase()}  ${d.ip}  `),
    `${(snap.router.model ?? snap.provider).toLowerCase()}  ${snap.router.url.replace(/^\w+:\/*/, "")}  `,
  ];

  return (
    <>
      <Backdrop lines={lines} />
      <div className="home">
        <header className="hero">
          <button type="button" className="hero-button" aria-label={`${copy.download} ${fmtMbps(down)}. ${copy.openTraffic}`} onClick={() => go("traffic")}>
            <Title big text={down == null ? "–.–" : down.toFixed(1)} />
          </button>
          <p>{copy.mbpsDown} · ↑ {fmtMbps(traffic?.warmup ? null : traffic?.uploadMbps)}</p>
          {update?.newer && <button type="button" className="text-button" onClick={() => go("settings")}>{copy.updateAvailable} {update.latest}</button>}
        </header>

        <div className="cards">
          <Card title={copy.wan} order={1} onOpen={() => go("router", "wan")}>
            <span className="big-icon" data-bad={!connected}><Icon name="internet" size={52} /></span>
            <strong>{connected ? copy.onlineNow : copy.offline}</strong>
            <p className="quiet">{wan.data?.ip ?? (wan.loading ? copy.loading : copy.noWanIp)}{optic.data && <><br />{copy.optic} {optic.data.rxPower} dBm</>}</p>
            <Button onClick={() => setChecking(true)}>{copy.check}</Button>
          </Card>

          <Card title={copy.devices} note={String(online.length)} order={2} onOpen={() => go("devices")}>
            {first.length ? (
              <ul className="notices">
                {first.map((d) => {
                  const signal = rssi(d.mac);
                  return (
                    <li key={d.mac}>
                      <button type="button" onClick={() => open(d.mac)}>
                        <Icon name={deviceKind(d)} size={18} />
                        <strong>{nameOf(d)}</strong>
                        <span>{signal == null ? d.ip : signal <= WEAK ? <Signal rssi={signal} /> : `${signal} dBm`}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            ) : <p className="quiet">{copy.noDevices}</p>}
            <Button onClick={() => go("devices")}>{copy.viewAll}</Button>
          </Card>

          <Card title={copy.router} note={snap.router.model ?? undefined} order={3} onOpen={() => go("router", "status")}>
            <button type="button" className="meter-button" aria-label={copy.openRouter} onClick={() => go("router", "status")}>
              <Meter label="RAM" percent={system?.memoryPercent} />
            </button>
            <p className="quiet">RAM · CPU {system?.cpuPercent == null ? "—" : `${system.cpuPercent}%`}<br />{copy.runningFor} {fmtUptime(system?.uptimeSecs) ?? "—"}</p>
            <Button onClick={() => go("router", "status")}>{copy.details}</Button>
          </Card>

          <Card title={problems.length ? copy.attention : copy.recent} note={problems.length ? String(problems.length) : undefined} order={4} onOpen={() => go("router", "log")}>
            {news.length ? (
              <ul className="notices">
                {news.slice(0, SHOWN).map((n, i) => (
                  <li key={i}>
                    <button type="button" className="plain-notice" onClick={() => (n.mac ? open(n.mac) : go("router", "log"))}>
                      {problems.length > 0 && <span className="dot" data-status="problem" />}
                      <strong>{withNames(n.text, devices)}</strong>
                      {n.when && <span>{n.when}</span>}
                    </button>
                  </li>
                ))}
              </ul>
            ) : <p className="quiet">{copy.noAlerts}</p>}
            <Button onClick={() => go("router", "log")}>{copy.openLog}</Button>
          </Card>
        </div>
      </div>
      {checking && <Diagnosis onClose={() => setChecking(false)} />}
    </>
  );
}

interface Step { id: string; ok: boolean; detail: string }

/** Walks from this computer out to the internet, and shows where it stops. */
function Diagnosis({ onClose }: { onClose: () => void }) {
  const { copy } = useApp();
  const [steps, setSteps] = useState<Step[] | null>(null);
  const [error, setError] = useState("");
  const [running, setRunning] = useState(false);
  const run = async () => {
    setRunning(true);
    setError("");
    try { setSteps((await invoke<{ steps: Step[] }>("diagnose_network")).steps); }
    catch (e) { setError(errText(e)); }
    finally { setRunning(false); }
  };
  return (
    <Dialog title={copy.check} closeLabel={copy.close} onClose={onClose}>
      {(close) => (
        <>
          <p className="quiet">{copy.checkWhy}</p>
          {steps && <ul className="sheet-list">{steps.map((s) => <li key={s.id} className="row"><span className="dot" data-status={s.ok ? "ok" : "problem"} /><span className="row-name">{s.detail}</span></li>)}</ul>}
          {error && <p className="problem" role="alert">{error}</p>}
          <div className="sheet-buttons">
            <Button onClick={close}>{copy.close}</Button>
            <Button strong working={running} onClick={() => void run()}>{steps ? copy.checkAgain : copy.start}</Button>
          </div>
        </>
      )}
    </Dialog>
  );
}
