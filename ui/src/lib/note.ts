import { useSyncExternalStore } from "react";

interface Note { text: string; bad: boolean }

let note: Note | null = null;
let timer = 0;
const listeners = new Set<() => void>();

function set(next: Note | null) {
  note = next;
  listeners.forEach((fn) => fn());
}

/** A short line above the dock about what just happened. Problems stay longer so they can be read. */
export function say(text: string, bad = false) {
  window.clearTimeout(timer);
  set({ text, bad });
  timer = window.setTimeout(() => set(null), bad ? 7000 : 2200);
}

export function useNote() {
  return useSyncExternalStore((fn) => {
    listeners.add(fn);
    return () => listeners.delete(fn);
  }, () => note);
}
