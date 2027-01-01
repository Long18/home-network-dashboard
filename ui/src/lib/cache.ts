import { invoke } from "@tauri-apps/api/core";

type Args = Record<string, unknown>;
interface Entry {
  ready: boolean;
  data: unknown;
  at: number;
  seq: number;
  pending?: Promise<unknown>;
}

const cache = new Map<string, Entry>();
let generation = 0;
const listeners = new Set<(key: string) => void>();

export function cacheKey(cmd: string, args?: Args) {
  return args ? `${cmd}:${JSON.stringify(args)}` : cmd;
}

export function cached<T>(cmd: string, args?: Args): { data: T; at: number } | undefined {
  const e = cache.get(cacheKey(cmd, args));
  return e?.ready ? { data: e.data as T, at: e.at } : undefined;
}

export function ttl(cmd: string) {
  if (cmd === "app_version") return Infinity;
  if (cmd === "check_update") return 30 * 60 * 1000;
  return 30000;
}

export function isFresh(cmd: string, args?: Args) {
  const c = cached(cmd, args);
  return Boolean(c && Date.now() - c.at < ttl(cmd));
}

function entry(key: string) {
  let e = cache.get(key);
  if (!e) {
    e = { ready: false, data: null, at: 0, seq: 0 };
    cache.set(key, e);
  }
  return e;
}

export function putCache(cmd: string, data: unknown, args?: Args) {
  const key = cacheKey(cmd, args);
  const e = entry(key);
  e.seq++;
  e.pending = undefined;
  e.ready = true;
  e.data = data;
  e.at = Date.now();
  listeners.forEach((fn) => fn(key));
}

export function readCached<T>(cmd: string, args?: Args, force = false): Promise<T> {
  const key = cacheKey(cmd, args);
  const e = entry(key);
  if (!force && e.pending) return e.pending as Promise<T>;
  const gen = generation;
  const seq = ++e.seq;
  const current = () => gen === generation && cache.get(key) === e && e.seq === seq;
  const p = (args ? invoke<T>(cmd, args) : invoke<T>(cmd)).then(
    (data) => {
      if (current()) {
        e.ready = true;
        e.data = data;
        e.at = Date.now();
        e.pending = undefined;
        listeners.forEach((fn) => fn(key));
      }
      return data;
    },
    (err) => {
      if (current()) e.pending = undefined;
      throw err;
    },
  );
  e.pending = p;
  return p;
}

export function subscribeCache(fn: (key: string) => void) {
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}

/** Keep showing data after a change, but fetch it again on the next visit. */
export function invalidateCache() {
  for (const e of cache.values()) {
    e.at = 0;
    e.seq++;
    e.pending = undefined;
  }
}

export function clearCache() {
  generation++;
  cache.clear();
}
