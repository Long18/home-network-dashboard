import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { useApp } from "../lib/app";
import { errText, nameOf, same } from "../lib/format";
import type { Copy } from "../lib/i18n";
import { say } from "../lib/note";
import type { Schedule } from "../lib/types";
import { Button } from "./Button";
import { Dialog } from "./Dialog";

const clock = (minutes: number) => `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;
const minutes = (text: string) => { const [h, m] = text.split(":").map(Number); return h * 60 + m; };
const dayNames = (copy: Copy) => copy.dayNames.split(" ");

export function hours(s: Schedule, copy: Copy) {
  const days = s.days === 127 ? copy.everyDay : dayNames(copy).filter((_, i) => s.days & (1 << i)).join(" ");
  return `${clock(s.from)}–${clock(s.to)} · ${days}`;
}

/** The hours one device is blocked. Saving is the confirmation, so it says what will happen. */
export function ScheduleDialog({ mac, onClose }: { mac: string; onClose: () => void }) {
  const { copy, snap, devices, refresh } = useApp();
  const old = snap.schedules[mac];
  const device = devices.find((d) => same(d.mac, mac));
  const [days, setDays] = useState(old?.days ?? 127);
  const [from, setFrom] = useState(clock(old?.from ?? 22 * 60));
  const [to, setTo] = useState(clock(old?.to ?? 6 * 60));
  const [working, setWorking] = useState<"" | "save" | "remove">("");
  const [error, setError] = useState("");

  const send = async (schedule: Omit<Schedule, "hold"> | null, close: () => void) => {
    setWorking(schedule ? "save" : "remove");
    setError("");
    try {
      await invoke("save_schedule", { mac, schedule });
      await refresh();
      say(copy.saved);
      close();
    } catch (e) {
      setError(errText(e));
    } finally {
      setWorking("");
    }
  };

  return (
    <Dialog title={`${copy.schedule} · ${device ? nameOf(device) : mac}`} closeLabel={copy.close} locked={Boolean(working)} onClose={onClose}>
      {(close) => (
        <form className="stack" onSubmit={(e) => { e.preventDefault(); void send({ days, from: minutes(from), to: minutes(to) }, close); }}>
          <div className="kinds" role="group" aria-label={copy.days}>
            {dayNames(copy).map((name, i) => <button key={name} type="button" role="checkbox" aria-checked={Boolean(days & (1 << i))} onClick={() => setDays(days ^ (1 << i))}>{name}</button>)}
          </div>
          <div className="pair">
            <label className="field"><span>{copy.blockFrom}</span><input type="time" required value={from} onChange={(e) => setFrom(e.target.value)} /></label>
            <label className="field"><span>{copy.blockTo}</span><input type="time" required value={to} onChange={(e) => setTo(e.target.value)} /></label>
          </div>
          <p className="quiet">{copy.scheduleWhy}</p>
          {error && <p className="problem" role="alert">{error}</p>}
          <div className="sheet-buttons">
            {old && <Button danger working={working === "remove"} onClick={() => void send(null, close)}>{copy.removeSchedule}</Button>}
            <Button strong submit working={working === "save"} blocked={days === 0 ? copy.pickDay : from === to && copy.pickHours}>{copy.save}</Button>
          </div>
        </form>
      )}
    </Dialog>
  );
}
