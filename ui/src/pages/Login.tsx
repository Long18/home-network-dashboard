import { invoke } from "../lib/backend";
import { motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Button } from "../components/Button";
import { Toggle } from "../components/Controls";
import { Title } from "../components/Title";
import { clearCache } from "../lib/cache";
import { errText } from "../lib/format";
import type { Copy } from "../lib/i18n";
import { sayProblem } from "../lib/note";
import type { FoundRouter, Snapshot } from "../lib/types";

interface Props { copy: Copy; snap: Snapshot | null; error: string; setError: (text: string) => void; onDone: () => Promise<void> }

export function Login({ copy, snap, error, setError, onDone }: Props) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [remember, setRemember] = useState(true);
  const [busy, setBusy] = useState("");
  const [found, setFound] = useState<FoundRouter[]>([]);
  const [scanning, setScanning] = useState(false);
  const started = useRef(false);
  const chosen = useRef("");
  const lock = snap?.lock;
  const left = lock && (lock.loginTimes ?? 0) > 0 ? Math.max(0, (lock.lockAfter || 3) - (lock.loginTimes ?? 0)) : null;
  const router = snap?.router;
  const others = found.length > 1 || (found.length === 1 && found[0].url !== router?.url);

  async function choose(url: string) {
    await invoke("select_main_router", { url });
    chosen.current = url;
    await onDone();
  }
  async function scan() {
    setScanning(true);
    try {
      const rows = await invoke<FoundRouter[]>("scan_main_routers");
      setFound(rows);
      if (rows.length && !router?.reachable) {
        await choose(rows[0].url);
        setError("");
      }
    } catch (e) {
      setError(errText(e));
    } finally {
      setScanning(false);
    }
  }
  useEffect(() => {
    void invoke<string | null>("saved_username").then((name) => { if (name) setUsername(name); }).catch(() => undefined);
    if (started.current) return;
    started.current = true;
    void invoke<Snapshot>("restore_session").then(async () => {
      await onDone();
      const next = await invoke<Snapshot>("get_snapshot");
      if (!next.authenticated && !next.router.reachable) await scan();
    }).catch(() => undefined);
  }, []);

  // The app may sign in again by itself after another sign-in took the session.
  const idle = useRef(true);
  idle.current = !busy && !scanning;
  useEffect(() => {
    const id = window.setInterval(() => {
      if (!idle.current || document.hidden) return;
      void invoke<Snapshot>("get_snapshot").then((next) => { if (next.authenticated) void onDone(); }).catch(() => undefined);
    }, 5000);
    return () => window.clearInterval(id);
  }, []);

  async function attempt(what: string, run: () => Promise<unknown>) {
    setBusy(what);
    setError("");
    try {
      await run();
      await onDone();
    } catch (e) {
      await onDone().catch(() => undefined);
      setError(errText(e));
      // Signed in, but the password was not kept. The form is gone by now, so say it above the dock.
      if (String(e).includes('"KEYCHAIN"')) sayProblem(e);
    } finally {
      setBusy("");
    }
  }
  const enter = (demo: string | null) => attempt(demo ?? "login", async () => {
    if (!demo && chosen.current) await invoke("select_main_router", { url: chosen.current });
    else await invoke("detect_router", { demo });
    clearCache();
    await invoke("login", { username: demo ? "demo" : username, password: demo ? "demo" : password, remember: demo ? false : remember });
    setPassword("");
  });
  const wait = (busy || scanning) && copy.loading;

  return (
    <main className="page">
      <motion.div className="login" initial={{ opacity: 0, y: 24 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.5, ease: [0.2, 0.9, 0.3, 1] }}>
        <header className="head">
          <Title text={copy.app} />
          <p className="quiet state" role="status">
            <span className="dot" data-status={router?.reachable ? "ok" : "problem"} />
            {scanning ? copy.scanning : `${router?.model || router?.provider || "—"} · ${router?.url ?? "—"}`}
          </p>
          <button type="button" className="text-button" aria-disabled={Boolean(wait)} onClick={() => { if (!wait) void scan(); }}>{copy.scanAgain}</button>
        </header>

        {others && (
          <div className="sheet-list" role="radiogroup" aria-label={copy.pickRouter}>
            {found.map((r) => (
              <button key={r.url} type="button" role="radio" className="row" aria-checked={r.url === router?.url} aria-disabled={Boolean(wait)} data-active={r.url === router?.url} onClick={() => { if (!wait) void attempt("choose", () => choose(r.url)); }}>
                <span className="dot" data-status={r.url === router?.url ? "ok" : undefined} />
                <span className="row-name">{r.name}</span>
                <span className="row-end">{r.ip}</span>
              </button>
            ))}
          </div>
        )}
        {lock?.lockLeft ? <p className="problem">{copy.lockedFor} {lock.lockLeft}s.</p> : left != null && <p className="problem">{left} {copy.attempts}</p>}
        {error && <p className="problem" role="alert">{error}</p>}

        <form className="stack" onSubmit={(e) => { e.preventDefault(); void enter(null); }}>
          <label className="field"><span>{copy.username}</span><input required value={username} autoComplete="username" autoCapitalize="none" onChange={(e) => setUsername(e.target.value)} /></label>
          <label className="field"><span>{copy.password}</span><input required type="password" value={password} autoComplete="current-password" onChange={(e) => setPassword(e.target.value)} /></label>
          <div className="sheet-list"><Toggle name={copy.savePassword} about={copy.savedWhy} on={remember} onChange={setRemember} /></div>
          <Button strong submit working={busy === "login"} blocked={lock?.lockLeft ? `${copy.lockedFor} ${lock.lockLeft}s` : wait}>{copy.login}</Button>
        </form>

        <footer>
          <p className="quiet">{copy.tryDemo}</p>
          <div className="head-row">
            <Button small working={busy === "huawei"} blocked={wait} onClick={() => void enter("huawei")}>Huawei</Button>
            <Button small working={busy === "openwrt"} blocked={wait} onClick={() => void enter("openwrt")}>OpenWrt</Button>
          </div>
        </footer>
      </motion.div>
    </main>
  );
}
