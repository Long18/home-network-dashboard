import { invoke } from "../lib/backend";
import { useState } from "react";
import { Card } from "../components/Card";
import { Choice, Facts, Loaded, OnOff, RowEnd, Search, Signal, Toggle } from "../components/Controls";
import { Icon } from "../components/Icon";
import { Title } from "../components/Title";
import { WifiCode } from "../components/WifiCode";
import { can, copyText, sectionsOf, useApp, type Section } from "../lib/app";
import { cached } from "../lib/cache";
import { capOk, deviceKind, fmtBytes, fmtUptime, fmtWhen, has, known, linkUp, nameOf, same, withNames, withUnit } from "../lib/format";
import { NETWORK_ARGS, type Device, type EthPort, type Lease, type NetEvent, type Network, type Optic, type Radio, type Station, type Wan } from "../lib/types";
import { REFRESH, useLoad } from "../lib/useLoad";

const VIEWS: Record<Section, () => React.ReactNode> = { status: Status, wan: Internet, wireless: Wireless, dhcp: Addresses, security: Security, qos: Priority, log: Log };

/** Everything the main router says about itself, one part at a time. */
export function Router() {
  const { copy, snap, section, go } = useApp();
  const sections = sectionsOf(snap);
  const View = VIEWS[sections.includes(section) ? section : "status"];
  return (
    <div className="column">
      <header className="head">
        <Title text={snap.router.model || copy.router} />
        <Choice label={copy.router} value={section} onChange={(id) => go("router", id)} options={sections.map((id) => [id, copy[id]] as const)} />
      </header>
      <View />
    </div>
  );
}

function Status() {
  const { copy, system } = useApp();
  const ports = useLoad<EthPort[]>("get_eth_ports", REFRESH);
  const percent = (v?: number | null) => (v == null ? null : `${v}%`);
  return (
    <>
      <Card title={copy.system} className="list">
        <Facts items={[
          ["CPU", percent(system?.cpuPercent)], ["RAM", percent(system?.memoryPercent)], [copy.uptime, fmtUptime(system?.uptimeSecs)],
          [copy.vendor, system?.vendor], [copy.hardware, system?.hardwareVersion], [copy.software, system?.softwareVersion],
          [copy.releaseTime, system?.releaseTime], ["ONT", [system?.ponMode, system?.ontStatus, system?.ontId].filter(Boolean).join(" · ")], ["Serial", system?.serial],
        ]} />
      </Card>
      <Card title={copy.ports} order={1} className="list">
        <Loaded load={ports}>{(rows) => (
          <Facts items={rows.map((p) => {
            const errors = (p.rxErrors ?? 0) + (p.txErrors ?? 0);
            return [`LAN${p.port}`, !linkUp(p) ? copy.noLink : [p.speed, p.txBytes != null && `↓ ${fmtBytes(p.txBytes)} ↑ ${fmtBytes(p.rxBytes)}`, errors && `${errors} ${copy.errors}`].filter(Boolean).join(" · ")] as const;
          })} />
        )}</Loaded>
      </Card>
    </>
  );
}

function Internet() {
  const { copy } = useApp();
  const wan = useLoad<Wan>("get_wan", REFRESH);
  const optic = useLoad<Optic>("get_optic", REFRESH);
  return (
    <>
      <Card title={copy.connection} note={wan.data ? (wan.data.connected ? copy.onlineNow : copy.offline) : undefined} className="list">
        <Loaded load={wan}>{(w) => <Facts items={[["IPv4", w.ip], ["Gateway", w.gateway], ["DNS", w.dns], [copy.mode, w.mode], ["VLAN", w.vlan], ["MTU", w.mtu], [copy.uptime, fmtUptime(w.uptimeSecs)], // A link-local address only works inside the house.
          ["IPv6", w.ipv6?.toLowerCase().startsWith("fe80") ? null : w.ipv6], ["DNS IPv6", w.ipv6Dns], ["DDNS", w.ddns], ["NTP", w.ntp]]} />}</Loaded>
      </Card>
      <Card title={copy.optic} order={1} className="list">
        <Loaded load={optic}>{(o) => <Facts items={[[copy.connection, /^(ok|up)$/i.test(o.link) ? copy.connected : o.link], ["RX", `${o.rxPower} dBm`], ["TX", `${o.txPower} dBm`], [copy.temperature, withUnit(o.temperature, "°C")], [copy.voltage, withUnit(o.voltage, "mV")], [copy.bias, withUnit(o.bias, "mA")]]} />}</Loaded>
      </Card>
    </>
  );
}

function Wireless() {
  const { copy, snap, devices, open } = useApp();
  const radios = useLoad<Radio[]>("get_wireless", REFRESH);
  const [code, setCode] = useState("");
  // Networks of the other routers, one row per name.
  const names = new Set(radios.data?.map((r) => r.ssid));
  const others = (cached<Network>("get_unified_network", NETWORK_ARGS)?.data.nodes ?? []).flatMap((n) =>
    n.wireless.filter((w) => w.enabled && w.ssid && !names.has(w.ssid) && names.add(w.ssid)).map((w) => ({ ssid: w.ssid, on: true, about: n.name })));
  const stations = useLoad<Station[]>("get_stations", REFRESH);
  return (
    <>
      <Card title={copy.networks} className="list">
        <Loaded load={radios}>{(rows) => (
          <ul>
            {[...rows.filter((r) => r.ssid).map((r) => ({ ssid: r.ssid, on: r.enabled, about: [r.channel != null && `${r.channel > 14 ? "5" : "2.4"} GHz · ${copy.channel} ${r.channel}`, r.encryption].filter(Boolean).join(" · ") })), ...others].map((r, i) => (
              <li key={`${r.ssid}-${i}`}>
                <button type="button" className="row" onClick={() => setCode(r.ssid)}>
                  <span className="dot" data-status={r.on ? "ok" : undefined} />
                  <span className="row-name">{r.ssid}</span>
                  <code>{r.about}</code>
                  <RowEnd action={copy.qr}>{r.on ? copy.active : copy.inactive}</RowEnd>
                </button>
              </li>
            ))}
          </ul>
        )}</Loaded>
        <p className="foot">{copy.qrWhy}</p>
      </Card>
      {code && <WifiCode ssid={code} onClose={() => setCode("")} />}
      <Card title={copy.stations} note={stations.data ? String(stations.data.length) : undefined} order={1} className="list">
        <Loaded load={stations}>{(rows) => (
          <ul>
            {[...rows].sort((a, b) => (b.rssi ?? -999) - (a.rssi ?? -999)).map((s) => {
              const d = devices.find((x) => same(x.mac, s.mac));
              return (
                <li key={s.mac}>
                  <button type="button" className="row" onClick={() => (d ? open(d.mac) : void copyText(s.mac, copy))}>
                    <Icon name={d ? deviceKind(d) : "wifi"} size={18} />
                    <span className="row-name">{d ? nameOf(d) : s.mac}</span>
                    <code>{[s.mode, s.snr != null && `SNR ${s.snr} dB`, s.txRate != null && `↓ ${s.txRate} ↑ ${s.rxRate ?? "—"} Mbps`].filter(Boolean).join(" · ")}</code>
                    <span className="row-end">{s.rssi == null ? "—" : <Signal rssi={s.rssi} />}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        )}</Loaded>
      </Card>
      {can(snap, "guest") && <Guest />}
      {can(snap, "mesh") && <Mesh />}
    </>
  );
}
function Guest() {
  const { copy } = useApp();
  const guest = useLoad<{ ssid: string; enabled: boolean }>("get_guest");
  // Not every firmware marks a network as the guest one.
  if (guest.err && !guest.data) return null;
  return <Card title={copy.guest} order={2} className="list"><Loaded load={guest}>{(g) => <Facts items={[[g.ssid, <OnOff on={g.enabled} />, g.ssid]]} />}</Loaded></Card>;
}
function Mesh() {
  const { copy } = useApp();
  const mesh = useLoad<{ enabled: boolean; apCount: number; note: string }>("get_mesh");
  return <Card title="EasyMesh" order={3} className="list"><Loaded load={mesh}>{(m) => <><Facts items={[[copy.state, <OnOff on={m.enabled} />, m.enabled ? copy.active : copy.inactive], [copy.nodes, m.apCount]]} />{m.note && <p className="foot">{m.note}</p>}</>}</Loaded></Card>;
}

function Addresses() {
  const { copy } = useApp();
  const pools = useLoad<Lease[]>("get_dhcp_pools");
  const reserved = useLoad<Lease[]>("get_static_dhcp");
  const leases = useLoad<Lease[]>("get_dhcp", REFRESH);
  return (
    <>
      <Card title={copy.pools} className="list"><Loaded load={pools}>{(rows) => <Facts items={rows.map((d) => [d.hostname || copy.pools, d.ip] as const)} />}</Loaded></Card>
      <Card title={copy.reserved} note={reserved.data?.length ? String(reserved.data.length) : undefined} order={1} className="list"><Loaded load={reserved}>{(rows) => <Leases rows={rows} />}</Loaded></Card>
      <Card title={copy.leases} note={leases.data ? String(leases.data.length) : undefined} order={2} className="list"><Loaded load={leases}>{(rows) => <Leases rows={rows} />}</Loaded></Card>
    </>
  );
}
function Leases({ rows }: { rows: Lease[] }) {
  const { copy, devices, open } = useApp();
  return (
    <ul>
      {rows.map((r) => {
        const d = devices.find((x) => same(x.mac, r.mac));
        return (
          <li key={r.mac + r.ip}>
            <button type="button" className="row" onClick={() => (d ? open(d.mac) : void copyText(r.ip, copy))}>
              <span className="row-name">{d ? nameOf(d) : known(r.hostname) || r.mac}</span>
              <code>{r.mac}</code>
              <span className="row-end">{r.ip}</span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function Security() {
  const { snap } = useApp();
  return (
    <>
      {can(snap, "firewall") && <Firewall />}
      {can(snap, "parental") && <Parental />}
    </>
  );
}
function Parental() {
  const { copy } = useApp();
  const parental = useLoad<{ enabled: boolean }>("get_parental");
  return <Card title={copy.parental} order={3} className="list"><Loaded load={parental}>{(p) => <Facts items={[[copy.state, <OnOff on={p.enabled} />, p.enabled ? copy.active : copy.inactive]]} />}</Loaded></Card>;
}
function Firewall() {
  const { copy } = useApp();
  const rules = useLoad<{ name: string; target: string; enabled: boolean }[]>("get_firewall");
  const dmz = useLoad<string | null>("get_dmz");
  const ports = useLoad<{ name: string; destIp: string; destPort?: string; proto?: string; srcDport?: string; enabled?: boolean }[]>("get_port_forwards");
  const alg = useLoad<{ name: string; enabled: boolean }[]>("get_alg");
  const word = (on: boolean) => (on ? copy.active : copy.inactive);
  return (
    <>
      <Card title={copy.firewall} className="list">
        <Loaded load={rules}>{(rows) => <Facts items={[...rows.map((r) => [rows.length === 1 ? copy.firewallLevel : r.name, r.target || <OnOff on={r.enabled} />, r.target || word(r.enabled)] as const), ["DMZ", dmz.loading ? "…" : dmz.err || dmz.data || copy.dmzOff]]} />}</Loaded>
      </Card>
      <Card title={copy.portForward} note={ports.data?.length ? String(ports.data.length) : undefined} order={1} className="list">
        <Loaded load={ports} empty={copy.noForward}>{(rows) => (
          <ul>
            {rows.map((p, i) => {
              const to = `${p.destIp}${p.destPort ? `:${p.destPort}` : ""}`;
              return (
                <li key={i}>
                  <button type="button" className="row" onClick={() => void copyText(to, copy)}>
                    <span className="dot" data-status={p.enabled !== false ? "ok" : undefined} />
                    <span className="row-name">{p.name || "—"}</span>
                    <code>{[p.proto, p.srcDport].filter(Boolean).join(" ")} → {to}</code>
                    <RowEnd action={copy.copyIt}>{word(p.enabled !== false)}</RowEnd>
                  </button>
                </li>
              );
            })}
          </ul>
        )}</Loaded>
      </Card>
      <Card title="ALG" order={2} className="list"><Loaded load={alg}>{(rows) => <Facts items={rows.map((a) => [a.name, <OnOff on={a.enabled} />, word(a.enabled)] as const)} />}</Loaded></Card>
    </>
  );
}

function Priority() {
  const { copy, snap, devices, ask, refresh } = useApp();
  const qos = useLoad<{ enabled?: boolean; managedMacs: string[]; rules?: { name: string; sourceIp: string; dscp: string }[] }>("get_qos");
  const on = (d: Device) => Boolean(qos.data?.managedMacs.some((m) => same(m, d.mac)));
  const change = (d: Device) => ask({
    title: `${on(d) ? copy.stopPriority : copy.priority} ${nameOf(d)}?`, body: on(d) ? undefined : copy.qosWhy,
    run: async () => { await invoke("set_qos", { mac: d.mac, dscp: 46, enabled: !on(d) }); await Promise.all([qos.reload(), refresh()]); },
  });
  return (
    <>
      {capOk(snap, "qosDscp") && qos.data && (
        <Card title={copy.priority} className="list">
          {devices.filter((d) => d.online).map((d) => <Toggle key={d.mac} name={nameOf(d)} about={nameOf(d) === d.ip ? undefined : d.ip} on={on(d)} blocked={d.protected && !on(d) && copy.protectWhy} onChange={() => change(d)} />)}
          <p className="foot">{copy.qosWhy}</p>
        </Card>
      )}
      <Card title={copy.rules} order={1} className="list">
        <Loaded load={qos}>{(q) => <Facts items={[[copy.state, <OnOff on={Boolean(q.enabled)} />, q.enabled ? copy.active : copy.inactive], ...(q.rules ?? []).map((r) => [r.name || r.sourceIp, `${r.sourceIp} · DSCP ${r.dscp}`] as const)]} />}</Loaded>
      </Card>
    </>
  );
}

interface Entry { text: string; when?: string; bad?: boolean }

function Log() {
  const { copy, devices } = useApp();
  const events = useLoad<NetEvent[]>("get_events", REFRESH);
  const modem = useLoad<string[]>("get_system_log");
  const app = useLoad<{ at: string; action: string; detail: string; ok?: boolean }[]>("get_log");
  const [source, setSource] = useState<"events" | "modem" | "app">("events");
  const [query, setQuery] = useState("");
  const load = { events, modem, app }[source];
  const entries: Entry[] = source === "events" ? (events.data ?? []).map((e) => ({ text: withNames(e.message, devices), when: fmtWhen(e.at) }))
    : source === "modem" ? (modem.data ?? []).map((text) => ({ text, bad: /error|critical|alert/i.test(text) }))
    : (app.data ?? []).map((e) => ({ text: `${e.action} ${e.detail}`, when: fmtWhen(e.at), bad: e.ok === false }));
  const shown = entries.filter((e) => has(e.text, query)).slice(0, 500);
  return (
    <>
      <div className="head-row">
        <Search value={query} onChange={setQuery} label={copy.filterLog} />
        <Choice label={copy.log} value={source} onChange={setSource} options={[["events", copy.events], ["modem", "Modem"], ["app", "App"]]} />
      </div>
      <Card title={copy.log} note={entries.length ? String(shown.length) : undefined} className="list">
        <Loaded load={load as typeof modem} empty={copy.noEvents}>{() => shown.length ? (
          <ul>
            {shown.map((e, i) => (
              <li key={i}>
                <button type="button" className="row line" onClick={() => void copyText(e.text, copy)}>
                  {e.bad && <span className="dot" data-status="problem" />}
                  <span className="row-name">{e.text}</span>
                  <RowEnd action={copy.copyIt}>{e.when}</RowEnd>
                </button>
              </li>
            ))}
          </ul>
        ) : <p className="none">{copy.empty}</p>}</Loaded>
      </Card>
    </>
  );
}
