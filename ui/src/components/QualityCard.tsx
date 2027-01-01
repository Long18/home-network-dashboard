import { useState } from "react";
import { copyText, useApp } from "../lib/app";
import { fmtWhen } from "../lib/format";
import type { Ping, Point, Quality } from "../lib/types";
import { useLoad } from "../lib/useLoad";
import { Button } from "./Button";
import { Card } from "./Card";
import { Chart } from "./Chart";
import { Choice, Loaded } from "./Controls";

const GAP = 3;

/** How well the connection holds, and where it breaks when it does. */
export function QualityCard({ order }: { order: number }) {
  const { copy, snap } = useApp();
  const [hours, setHours] = useState(24);
  const load = useLoad<Quality>("get_quality", 60000, { hours });
  const places = { home: copy.placeHome, line: copy.placeLine, outside: copy.placeOutside };

  // A lost ping or a pause of the app ends the line.
  const toPoints = (q: Quality): Point[] => {
    const step = Math.max(60, (hours * 3600) / 360);
    return q.points.flatMap((p, i) => {
      const before = q.points[i - 1];
      const point = { at: p.at, down: p.outside.ms ?? 0, up: p.home.ms ?? 0, gap: p.outside.ms == null };
      return before && p.at - before.at > step * GAP ? [{ ...point, at: before.at + 1, gap: true }, point] : [point];
    });
  };
  const text = (p: Ping | null) => (p ? `${p.ms == null ? "—" : `${p.ms} ms`} · ${p.loss}%` : "—");
  const report = (q: Quality) => [
    `${copy.quality}: ${hours} h, ${q.minutes} ${copy.minutes}`,
    `${copy.toRouter}: ${text(q.home)} ${copy.loss}`,
    `${copy.toProvider}: ${text(q.line)} ${copy.loss}`,
    `${copy.toInternet}: ${text(q.outside)} ${copy.loss}`,
    `${copy.troubleCount}: ${q.troubles.length}`,
    ...q.troubles.map((t) => `${fmtWhen(t.at)}  ${places[t.place]}  ${t.loss}%`),
  ].join("\n");

  return (
    <Card title={copy.quality} order={order}>
      <Choice label={copy.quality} value={hours} onChange={setHours} options={[[1, copy.hour1], [24, copy.hours24], [168, copy.days7]]} />
      <Loaded load={load}>{(q) => !q.minutes ? <p className="none">{snap.demo ? copy.qualityDemo : snap.measureQuality ? copy.warmup : copy.qualityOff}</p> : (
        <>
          <p className="verdict"><span className="dot" data-status={q.verdict ? "problem" : "ok"} />{q.verdict ? places[q.verdict] : copy.qualityGood}</p>
          <dl className="stats three">
            <div><dt>{copy.toRouter}</dt><dd>{text(q.home)}</dd></div>
            <div><dt>{copy.toProvider}</dt><dd>{text(q.line)}</dd></div>
            <div><dt>{copy.toInternet}</dt><dd>{text(q.outside)}</dd></div>
          </dl>
          <Chart points={toPoints(q)} unit="ms" names={[copy.toInternet, copy.toRouter]} />
          {q.troubles.length > 0 && <p className="foot">{copy.lastTrouble}: {fmtWhen(q.troubles[0].at)}, {places[q.troubles[0].place].toLowerCase()}</p>}
          <div className="sheet-buttons"><Button small onClick={() => void copyText(report(q), copy)}>{copy.copyReport}</Button></div>
        </>
      )}</Loaded>
      <p className="foot">{copy.qualityWhy}</p>
    </Card>
  );
}
