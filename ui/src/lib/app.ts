import { createContext, useContext } from "react";
import type { Copy } from "./i18n";
import { capOk } from "./format";
import { say, sayProblem } from "./note";
import type { Device, Point, Snapshot, System, Traffic, Update } from "./types";

export const PAGES = ["home", "network", "devices", "traffic", "router", "settings"] as const;
export type Page = (typeof PAGES)[number];
export const SECTIONS = ["status", "wan", "wireless", "dhcp", "security", "qos", "log"] as const;
export type Section = (typeof SECTIONS)[number];

export interface Confirm { title: string; body?: string; danger?: boolean; run: () => Promise<unknown> }

export interface AppState {
  copy: Copy; snap: Snapshot; devices: Device[]; samples: Point[]; traffic: Traffic | null; system: System | null;
  section: Section; update: Update | null; updating: boolean;
  refresh: () => Promise<void>;
  go: (page: Page, section?: Section) => void;
  /** Opens a device by MAC, or by the key of a device that has none. */
  open: (key: string) => void;
  ask: (confirm: Confirm) => void;
  /** Opens the blocking hours of a device. */
  plan: (mac: string) => void;
  install: () => void;
}

export const AppContext = createContext<AppState | null>(null);
export function useApp(): AppState {
  const app = useContext(AppContext);
  if (!app) throw new Error("useApp needs the signed-in app around it");
  return app;
}

/** Which readings this router can answer. */
export type Feature = "guest" | "parental" | "wireless" | "dhcp" | "firewall" | "mesh" | "qos" | "macFilter";
export function can(snap: Snapshot, feature: Feature) {
  const { capabilities: caps, provider, demo } = snap;
  switch (feature) {
    case "parental": case "mesh": return caps[feature] === "available" || demo;
    case "wireless": case "dhcp": return provider === "openwrt" || capOk(snap, feature);
    case "firewall": return capOk(snap, "firewall") || capOk(snap, "portForward");
    case "qos": return capOk(snap, "qosDscp") || provider === "openwrt";
    default: return capOk(snap, feature);
  }
}
export function sectionsOf(snap: Snapshot): Section[] {
  return SECTIONS.filter((id) =>
    id === "security" ? can(snap, "firewall") || can(snap, "parental") : id === "status" || id === "wan" || id === "log" ? true : can(snap, id));
}

export async function copyText(text: string, copy: Copy) {
  try { await navigator.clipboard.writeText(text); say(copy.copied); }
  catch { sayProblem(copy.notCopied); }
}
