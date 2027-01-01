import { useState, type PointerEvent } from "react";
import { useApp } from "../lib/app";
import { fmtWhen } from "../lib/format";
import type { Point } from "../lib/types";

function niceMax(v: number) {
  if (v <= 1) return 1;
  const p = 10 ** Math.floor(Math.log10(v));
  return ([1, 2, 3, 4, 6, 8, 10].find((n) => n * p >= v) || 10) * p;
}

/** Download and upload over time. The pointer reads the values at one moment. `plain` leaves the times out. */
export function Chart({ points, tall, plain, unit = "Mbps", names }: { points: Point[]; tall?: boolean; plain?: boolean; unit?: string; names?: [string, string] }) {
  const { copy } = useApp();
  const [downName, upName] = names ?? [copy.download, copy.upload];
  const value = (v: number) => `${v.toFixed(1)} ${unit}`;
  const [hover, setHover] = useState<number | null>(null);
  const real = points.filter((p) => !p.gap);
  if (real.length < 2) return <p className="none">{real.length ? copy.warmup : copy.noHistory}</p>;
  const start = real[0].at, span = Math.max(1, real[real.length - 1].at - start);
  const max = niceMax(Math.max(...real.flatMap((p) => [p.down, p.up])));
  const x = (p: Point) => ((p.at - start) / span) * 100;
  const y = (v: number) => 100 - (v / max) * 100;
  // A gap ends the line, so missing time is not drawn as traffic.
  const parts: Point[][] = [[]];
  for (const p of points) { if (p.gap) parts.push([]); else parts[parts.length - 1].push(p); }
  const draw = (key: "down" | "up") => parts.filter((r) => r.length > 1).map((r, i) => {
    const line = r.map((p) => `${x(p).toFixed(2)},${y(p[key]).toFixed(2)}`).join(" ");
    return (
      <g key={key + i} className={key}>
        {key === "down" && <polygon points={`${x(r[0])},100 ${line} ${x(r[r.length - 1])},100`} />}
        <polyline vectorEffect="non-scaling-stroke" points={line} />
      </g>
    );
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
    <figure className="chart" data-tall={tall}>
      <figcaption>
        <span className="key down">{downName}{shown && <b> {value(shown.down)}</b>}</span>
        <span className="key up">{upName}{shown && <b> {value(shown.up)}</b>}</span>
      </figcaption>
      <div className="chart-plot" onPointerMove={move} onPointerLeave={() => setHover(null)}>
        <span className="chart-max">{max} {unit}</span>
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={`${downName}, ${upName}. ${copy.peak} ${max} ${unit}`}>{draw("up")}{draw("down")}</svg>
        {shown && <span className="chart-cursor" style={{ left: `${x(shown)}%` }} />}
      </div>
      {!plain && <div className="chart-axis"><span>{fmtWhen(start)}</span><span>{shown ? fmtWhen(shown.at) : ""}</span><span>{fmtWhen(start + span)}</span></div>}
    </figure>
  );
}
