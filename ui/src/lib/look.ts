import { useSyncExternalStore } from "react";

export const STYLES = ["modern", "space", "tui"] as const;
export const COLOURS = ["moss", "slate", "ember", "honey", "phosphor"] as const;
export const MODES = ["auto", "light", "dark"] as const;
export const BLURS = ["off", "soft", "strong"] as const;

export interface Look {
  style: (typeof STYLES)[number];
  colour: (typeof COLOURS)[number];
  /** The backend owns this one. It is kept here too so the first frame has the right colours. */
  mode: (typeof MODES)[number];
  blur: (typeof BLURS)[number];
  /** How solid the window is, from 0 to 100. */
  opacity: number;
  motion: boolean;
  /** Read every router again while the Network page is open. */
  autoRefresh: boolean;
}

const KEY = "hnd-look";
const DEFAULTS: Look = { style: "modern", colour: "moss", mode: "auto", blur: "strong", opacity: 78, motion: true, autoRefresh: true };
/** Each style starts in the colour it was drawn for. Any colour can be picked afterwards. */
export const HOME_COLOUR: Record<Look["style"], Look["colour"]> = { modern: "moss", space: "slate", tui: "phosphor" };

function read(): Look {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return DEFAULTS;
  }
}

let look = read();
const listeners = new Set<() => void>();
const dark = matchMedia("(prefers-color-scheme: dark)");
const inApp = "__TAURI_INTERNALS__" in window;

/** Colours the window's own buttons, and blurs what is behind the window. */
async function showWindow() {
  const { Effect, EffectState, getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  await win.setTheme(look.mode === "auto" ? null : look.mode);
  if (look.blur === "off") await win.clearEffects();
  else await win.setEffects({ effects: [Effect.UnderWindowBackground, Effect.Acrylic], state: EffectState.Active });
}

function show() {
  const root = document.documentElement;
  Object.assign(root.dataset, {
    style: look.style,
    colour: look.colour,
    mode: look.mode === "auto" ? (dark.matches ? "dark" : "light") : look.mode,
    blur: look.blur,
    motion: look.motion ? "on" : "off",
  });
  root.style.setProperty("--opacity", `${look.opacity}%`);
}

export function setLook(change: Partial<Look>) {
  const before = look;
  look = { ...look, ...change };
  if ((Object.keys(change) as (keyof Look)[]).every((key) => before[key] === look[key])) return;
  localStorage.setItem(KEY, JSON.stringify(look));
  show();
  // Without the effect the window is only less pretty, so a failure is not worth an error message.
  if (inApp && (before.mode !== look.mode || before.blur !== look.blur)) void showWindow().catch(() => {});
  listeners.forEach((fn) => fn());
}

export function startLook() {
  // Only a real window can show the desktop behind it. Anything else gets a painted backdrop.
  document.documentElement.dataset.window = inApp && !navigator.userAgent.includes("Linux") ? "real" : "painted";
  show();
  if (inApp) void showWindow().catch(() => {});
  dark.addEventListener("change", show);
}

export function useLook(): Look {
  return useSyncExternalStore((fn) => {
    listeners.add(fn);
    return () => listeners.delete(fn);
  }, () => look);
}
