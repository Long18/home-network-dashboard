import { invoke } from "@tauri-apps/api/core";
import type { Confirm } from "./app";
import { nameOf } from "./format";
import type { Copy } from "./i18n";
import type { Device } from "./types";

type Refresh = () => Promise<void>;
type Kind = "block" | "unblock" | "kick";

const WHY = { block: "blockWhy", unblock: "unblockWhy", kick: "kickWhy" } as const;

const send = (kind: Kind, d: Device) =>
  kind === "kick" ? invoke("kick_device", { mac: d.mac }) : invoke("set_block", { mac: d.mac, block: kind === "block" });

/** One device or many, always confirmed first. Those that failed are named. */
export function change(kind: Kind, rows: Device[], copy: Copy, refresh: Refresh): Confirm {
  const names = rows.map(nameOf).join(", ");
  const many = rows.length > 1;
  return {
    title: many ? `${copy[kind]} ${rows.length} ${copy.allOf}?` : `${copy[kind]} ${names}?`,
    body: many ? `${copy[WHY[kind]]} ${names}` : copy[WHY[kind]],
    danger: kind === "block",
    run: async () => {
      const failed: unknown[] = [];
      const left: string[] = [];
      for (const d of rows) {
        try { await send(kind, d); } catch (e) { failed.push(e); left.push(nameOf(d)); }
      }
      await refresh();
      if (failed.length) throw many ? new Error(left.join(", ")) : failed[0];
    },
  };
}
