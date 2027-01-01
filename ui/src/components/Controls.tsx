import { motion } from "motion/react";
import { useId, type ReactNode } from "react";
import { copyText, useApp } from "../lib/app";
import { WEAK } from "../lib/format";
import type { Load } from "../lib/useLoad";
import { Icon } from "./Icon";

/** One of a few. The marker slides to the picked one. */
export function Choice<T extends string | number>(props: { label: string; options: readonly (readonly [T, string])[]; value: T; onChange: (value: T) => void }) {
  const { label, options, value, onChange } = props;
  const id = useId();
  return (
    <div className="choice" role="radiogroup" aria-label={label}>
      {options.map(([option, text]) => (
        <button key={option} type="button" role="radio" aria-checked={option === value} onClick={() => onChange(option)}>
          {option === value && <motion.span layoutId={id} className="choice-thumb" transition={{ duration: 0.2, ease: [0.2, 0.9, 0.3, 1] }} />}
          <span>{text}</span>
        </button>
      ))}
    </div>
  );
}

export function Setting({ name, about, children }: { name: ReactNode; about?: ReactNode; children?: ReactNode }) {
  return (
    <div className="setting">
      <div>
        <h3>{name}</h3>
        {about && <p>{about}</p>}
      </div>
      {children}
    </div>
  );
}

/** The whole row is the switch, so there is no small target to aim for. */
export function Toggle({ name, about, on, onChange, blocked }: { name: ReactNode; about?: ReactNode; on: boolean; onChange: (on: boolean) => void; blocked?: string | false }) {
  return (
    <button type="button" role="switch" className="setting" aria-checked={on} aria-disabled={Boolean(blocked)} title={blocked || undefined} onClick={() => { if (!blocked) onChange(!on); }}>
      <span className="setting-text">
        <span>{name}</span>
        {about && <small>{about}</small>}
      </span>
      <span className="switch"><span /></span>
    </button>
  );
}

export function Search({ value, onChange, label }: { value: string; onChange: (value: string) => void; label: string }) {
  return (
    <label className="search">
      <Icon name="search" size={18} />
      <input type="search" value={value} placeholder={label} aria-label={label} onChange={(e) => onChange(e.target.value)} />
    </label>
  );
}

/** Shows what the row says now, and what a press does while the pointer is on it. */
export function RowEnd({ children, action }: { children: ReactNode; action: string }) {
  return (
    <span className="row-end swap">
      <span>{children}</span>
      <span aria-hidden="true">{action}</span>
    </span>
  );
}

/** Readings, one per row. A press copies the value. Readings the router did not give are left out. */
export function Facts({ items }: { items: (readonly [string, ReactNode, string?] | false | null | undefined)[] }) {
  const { copy } = useApp();
  const known = items.filter((item) => item && item[1] != null && item[1] !== "") as (readonly [string, ReactNode, string?])[];
  if (!known.length) return <p className="none">{copy.empty}</p>;
  return (
    <ul>
      {known.map(([name, value, text], i) => (
        <li key={`${name}-${i}`}>
          <button type="button" className="row fact" onClick={() => void copyText(text ?? String(value), copy)}>
            <span className="row-name">{name}</span>
            <RowEnd action={copy.copyIt}>{value}</RowEnd>
          </button>
        </li>
      ))}
    </ul>
  );
}

export function OnOff({ on }: { on: boolean }) {
  const { copy } = useApp();
  return <span className="state"><span className="dot" data-status={on ? "ok" : undefined} />{on ? copy.active : copy.inactive}</span>;
}

export function Signal({ rssi }: { rssi: number }) {
  const level = rssi >= -55 ? 4 : rssi >= -65 ? 3 : rssi > WEAK ? 2 : 1;
  return <span className="state" data-bad={level === 1}><Icon name={`signal${level}`} size={16} />{rssi} dBm</span>;
}

/** Light bars while loading, the router's own reason on failure, and the content otherwise. */
export function Loaded<T>({ load, empty, children }: { load: Load<T>; empty?: string; children: (data: NonNullable<T>) => ReactNode }) {
  const { copy } = useApp();
  const { data, err, loading } = load;
  if (data == null && loading) return <div className="waiting" role="status" aria-label={copy.loading}><span /><span /></div>;
  if (data == null && err) return <p className="none">{copy.unread}: {err}</p>;
  if (data == null || (Array.isArray(data) && !data.length)) return <p className="none">{empty ?? copy.empty}</p>;
  return <>{children(data as NonNullable<T>)}</>;
}
