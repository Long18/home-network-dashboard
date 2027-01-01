import { useState } from "react";
import { Card } from "../components/Card";
import { QualityCard } from "../components/QualityCard";
import { Chart } from "../components/Chart";
import { Choice, Loaded, RowEnd, Search } from "../components/Controls";
import { Title } from "../components/Title";
import { copyText, useApp } from "../lib/app";
import { fmtBytes, fmtMbps, has, nameOf, toPoints } from "../lib/format";
import type { Destinations as Data, History, SsidTraffic } from "../lib/types";
import { REFRESH, useLoad } from "../lib/useLoad";

export function Traffic() {
  const { copy, samples, traffic } = useApp();
  const [hours, setHours] = useState(24);
  const history = useLoad<History>("get_history", REFRESH, { hours });
  const ssid = useLoad<SsidTraffic[]>("get_ssid_traffic", 10000);
  const most = Math.max(1, ...(ssid.data ?? []).map((r) => (r.received ?? 0) + (r.sent ?? 0)));
  const links = [...(history.data?.ssid ?? []), ...(history.data?.lan ?? [])];
  const [link, setLink] = useState("");
  const shown = links.find((r) => r.name === link) ?? links[0];

  return (
    <div className="column">
      <header className="head">
        <Title text={copy.traffic} />
        <p className="quiet">↓ {fmtMbps(traffic?.warmup ? null : traffic?.downloadMbps)} · ↑ {fmtMbps(traffic?.warmup ? null : traffic?.uploadMbps)}</p>
      </header>

      <Card title={copy.live}><Chart points={samples} /></Card>

      <QualityCard order={1} />

      <Card title={copy.trend} order={2}>
        <Choice label={copy.trend} value={hours} onChange={setHours} options={[[24, copy.hours24], [168, copy.days7], [720, copy.days30]]} />
        <Loaded load={history}>{(h) => (
          <>
            <dl className="stats">
              <div><dt>{copy.downloaded}</dt><dd>{fmtBytes(h.downloadedBytes)}</dd></div>
              <div><dt>{copy.uploaded}</dt><dd>{fmtBytes(h.uploadedBytes)}</dd></div>
              <div><dt>{copy.peak} ↓</dt><dd>{fmtMbps(h.peakDownloadMbps)}</dd></div>
              <div><dt>{copy.peak} ↑</dt><dd>{fmtMbps(h.peakUploadMbps)}</dd></div>
            </dl>
            <Chart tall points={toPoints(h.points)} />
          </>
        )}</Loaded>
        <p className="foot">{copy.estimated}</p>
      </Card>

      <Card title={copy.ssidTraffic} order={3}>
        <Loaded load={ssid}>{(rows) => (
          <ul className="usage">
            {rows.map((r) => {
              const down = r.received ?? 0, up = r.sent ?? 0;
              return (
                <li key={r.ssid}>
                  <div><strong>{r.ssid}</strong><span>↓ {fmtBytes(down)} · ↑ {fmtBytes(up)}</span></div>
                  <div className="usage-bar"><i className="down" style={{ width: `${(down / most) * 100}%` }} /><i className="up" style={{ width: `${(up / most) * 100}%` }} /></div>
                </li>
              );
            })}
          </ul>
        )}</Loaded>
        <p className="foot">{copy.perDeviceWhy}</p>
      </Card>

      {shown && (
        <Card title={copy.linkTrend} order={4}>
          <Choice label={copy.linkTrend} value={shown.name} onChange={setLink} options={links.map((r) => [r.name, r.name] as const)} />
          <Chart points={toPoints(shown.points)} />
          <p className="foot">{history.data?.ssid?.includes(shown) ? copy.ssidWhy : copy.lanWhy}</p>
        </Card>
      )}

      <Destinations />
    </div>
  );
}

function Destinations() {
  const { copy, devices } = useApp();
  const load = useLoad<Data>("get_destinations", REFRESH);
  const [query, setQuery] = useState("");
  const who = (ip?: string | null) => { const d = devices.find((x) => x.ip === ip); return d ? nameOf(d) : (ip ?? ""); };
  const rows = load.data?.items.filter((r) => has(`${r.host} ${r.ip} ${who(r.device)}`, query)) ?? [];
  const ready = load.data?.capability === "available" && load.data.items.length > 0;
  return (
    <Card title={copy.destinations} note={ready ? String(load.data!.items.length) : undefined} order={5} className={ready ? "list" : ""}>
      <Loaded load={load}>{(d) => d.capability !== "available" ? <p className="none">{copy.destWhy}</p> : !d.items.length ? <p className="none">{d.message || copy.empty}</p> : (
        <>
          <div className="list-search"><Search value={query} onChange={setQuery} label={copy.searchDest} /></div>
          <ul>
            {rows.slice(0, 200).map((r, i) => (
              <li key={i}>
                <button type="button" className="row" onClick={() => void copyText(r.host || r.ip, copy)}>
                  <span className="row-name">{r.host || r.ip}</span>
                  <code>{[r.host && r.ip, r.proto?.toUpperCase()].filter(Boolean).join(" · ")}</code>
                  <RowEnd action={copy.copyIt}>{who(r.device)}</RowEnd>
                </button>
              </li>
            ))}
          </ul>
          {!rows.length && <p className="none">{copy.empty}</p>}
        </>
      )}</Loaded>
    </Card>
  );
}
