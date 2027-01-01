import { useCallback, useEffect, useRef, useState } from "react";
import { cacheKey, cached, isFresh, readCached, subscribeCache } from "./cache";
import { errText } from "./format";

export interface Load<T> { data: T | null; err: string; loading: boolean; reload: () => Promise<void> }

/** How often an open page reads the router again. */
export const REFRESH = 30000;

/** One router reading, shared through the cache. `every` is in milliseconds, 0 reads once. */
export function useLoad<T>(cmd: string, every = 0, args?: Record<string, unknown>): Load<T> {
  const key = cacheKey(cmd, args);
  const latest = useRef(args);
  latest.current = args;
  const initial = () => {
    const c = cached<T>(cmd, args);
    return { key, data: c ? c.data : (null as T | null), err: "", loading: !c };
  };
  const [state, setState] = useState(initial);
  const alive = useRef(true);

  const load = useCallback(async (force: boolean) => {
    try {
      const data = await readCached<T>(cmd, latest.current, force);
      if (alive.current) setState({ key, data: cached<T>(cmd, latest.current)?.data ?? data, err: "", loading: false });
    } catch (e) {
      if (alive.current) setState((prev) => ({ key, data: prev.key === key ? prev.data : null, err: errText(e), loading: false }));
    }
  }, [cmd, key]);

  useEffect(() => {
    alive.current = true;
    if (!isFresh(cmd, latest.current)) void load(false);
    const unsubscribe = subscribeCache((changed) => {
      const c = changed === key && cached<T>(cmd, latest.current);
      if (c && alive.current) setState({ key, data: c.data, err: "", loading: false });
    });
    const id = every ? window.setInterval(() => { if (!document.hidden) void load(false); }, every) : 0;
    return () => { alive.current = false; unsubscribe(); window.clearInterval(id); };
  }, [load, every, cmd, key]);

  const reload = useCallback(() => load(true), [load]);
  const shown = state.key === key ? state : initial();
  return { data: shown.data, err: shown.err, loading: shown.loading, reload };
}
