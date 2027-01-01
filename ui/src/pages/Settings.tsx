import { invoke } from "../lib/backend";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import { Button } from "../components/Button";
import { Card } from "../components/Card";
import { Choice, Setting, Toggle } from "../components/Controls";
import { Title } from "../components/Title";
import { useApp } from "../lib/app";
import { clearCache } from "../lib/cache";
import { BLURS, COLOURS, HOME_COLOUR, MODES, setLook, STYLES, useLook, type Look } from "../lib/look";
import { say, sayProblem } from "../lib/note";
import type { Update } from "../lib/types";
import { useLoad } from "../lib/useLoad";

const RELEASES = "https://github.com/Long18/home-network-dashboard/releases";
const STYLE_NAMES = { modern: "Modern", space: "Space", tui: "TUI" };

export function Settings() {
  const { copy, snap, refresh, updating, install } = useApp();
  const look = useLook();
  const routerUrl = snap.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap.router.url;
  const [url, setUrl] = useState(routerUrl);
  const version = useLoad<string>("app_version");
  const updates = useLoad<Update>("check_update");
  const [checking, setChecking] = useState(false);
  const update = updates.data;

  const store = async (nextUrl: string, theme: string) => {
    try { await invoke("save_settings", { routerUrl: nextUrl, provider: "auto", theme }); await refresh(); }
    catch (e) { sayProblem(e); }
  };
  const setMode = (mode: Look["mode"]) => { setLook({ mode }); void store(routerUrl, mode); };
  const setLanguage = async (language: string) => {
    try { await invoke("set_language", { language }); clearCache(); await refresh(); } catch (e) { sayProblem(e); }
  };
  const setNotify = async (change: Partial<typeof snap.notify>) => {
    try { await invoke("set_notify", { notify: { ...snap.notify, ...change } }); await refresh(); } catch (e) { sayProblem(e); }
  };
  const [testing, setTesting] = useState(false);
  const sendTest = async () => {
    setTesting(true);
    try { await invoke("test_notification"); say(copy.sent); } catch (e) { sayProblem(e); } finally { setTesting(false); }
  };
  const setMeasure = async (on: boolean) => {
    try { await invoke("set_measure_quality", { on }); await refresh(); } catch (e) { sayProblem(e); }
  };
  const signOut = async () => {
    clearCache();
    try { await invoke("logout"); clearCache(); await refresh(); } catch (e) { sayProblem(e); }
  };

  return (
    <div className="column">
      <header className="head"><Title text={copy.settings} /></header>

      <Card title={copy.appearance} className="list">
        <Setting name={copy.style}><Choice label={copy.style} value={look.style} onChange={(style) => setLook({ style, colour: HOME_COLOUR[style] })} options={STYLES.map((s) => [s, STYLE_NAMES[s]] as const)} /></Setting>
        <Setting name={copy.colour}>
          <div className="colours" role="radiogroup" aria-label={copy.colour}>
            {COLOURS.map((c) => <button key={c} type="button" role="radio" data-colour={c} aria-checked={c === look.colour} aria-label={c} title={c} onClick={() => setLook({ colour: c })} />)}
          </div>
        </Setting>
        <Setting name={copy.brightness}><Choice label={copy.brightness} value={look.mode} onChange={setMode} options={MODES.map((m) => [m, copy[m]] as const)} /></Setting>
        <Setting name={copy.language}><Choice label={copy.language} value={snap.language === "vi" ? "vi" : "en"} onChange={(l) => void setLanguage(l)} options={[["en", "English"], ["vi", "Tiếng Việt"]]} /></Setting>
      </Card>

      <Card title={copy.window} order={1} className="list">
        <Setting name={copy.blur}><Choice label={copy.blur} value={look.blur} onChange={(blur) => setLook({ blur })} options={BLURS.map((b) => [b, copy[b]] as const)} /></Setting>
        <Setting name={copy.opacity}>
          <div className="slider">
            <input type="range" min={0} max={100} value={look.opacity} aria-label={copy.opacity} style={{ ["--part" as string]: `${look.opacity}%` }} onChange={(e) => setLook({ opacity: e.target.valueAsNumber })} />
            <output>{look.opacity}</output>
          </div>
        </Setting>
        <Toggle name={copy.animations} on={look.motion} onChange={(motion) => setLook({ motion })} />
      </Card>

      <Card title={copy.notifications} order={2} className="list">
        <Toggle name={copy.notifyNew} about={copy.notifyNewWhy} on={snap.notify.newDevice} onChange={(newDevice) => void setNotify({ newDevice })} />
        <Toggle name={copy.notifyInternet} about={copy.notifyInternetWhy} on={snap.notify.internet} onChange={(internet) => void setNotify({ internet })} />
        <Setting name={copy.notifyTest} about={copy.notifyTestWhy}><Button working={testing} onClick={() => void sendTest()}>{copy.send}</Button></Setting>
      </Card>

      <Card title={copy.updates} order={3} className="list">
        <Setting name={`${copy.app} ${version.data ?? update?.current ?? ""}`} about={updates.err || (update ? (update.newer ? `${copy.updateAvailable} ${update.latest}` : copy.upToDate) : copy.loading)}>
          {update?.newer ? <Button strong working={updating} onClick={install}>{copy.installUpdate}</Button>
            : <Button working={checking} onClick={() => { setChecking(true); void updates.reload().finally(() => setChecking(false)); }}>{copy.checkUpdate}</Button>}
        </Setting>
        {update?.newer && update.notes && <p className="foot notes">{update.notes}</p>}
        <Setting name={copy.allReleases}><Button onClick={() => void openUrl(RELEASES)}>GitHub</Button></Setting>
      </Card>

      <Card title={copy.router} order={4} className="list">
        <form className="setting" onSubmit={(e) => { e.preventDefault(); if (url.trim() !== routerUrl) void store(url.trim(), look.mode).then(() => say(copy.saved)); }}>
          <label className="field"><span>{copy.modemAddress}</span><input value={url} inputMode="url" required onChange={(e) => setUrl(e.target.value)} /></label>
          <Button submit blocked={url.trim() === routerUrl && copy.nothingChanged}>{copy.save}</Button>
        </form>
        {!snap.demo && <SavedPassword />}
        <Toggle name={copy.measureQuality} about={copy.measureQualityWhy} on={snap.measureQuality} onChange={(on) => void setMeasure(on)} />
        <Toggle name={copy.autoRefresh} about={copy.autoRefreshWhy} on={look.autoRefresh} onChange={(autoRefresh) => setLook({ autoRefresh })} />
        <Setting name={snap.demo ? "Demo" : (snap.username ?? copy.username)} about={copy.logoutWhy}><Button onClick={() => void signOut()}>{copy.logout}</Button></Setting>
      </Card>
      <p className="none">{copy.keepRunning}</p>
    </div>
  );
}

/** The switch is the real state of the OS keychain, so it moves only after the keychain answers. */
function SavedPassword() {
  const { copy } = useApp();
  const [saved, setSaved] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let stop = false;
    invoke<string | null>("saved_username").then((u) => { if (!stop) setSaved(Boolean(u)); }).catch((e) => sayProblem(e));
    return () => { stop = true; };
  }, []);
  const change = async (save: boolean) => {
    setBusy(true);
    try { setSaved(await invoke<boolean>("set_saved_password", { save })); }
    catch (e) { sayProblem(e); }
    finally { setBusy(false); }
  };
  return <Toggle name={copy.savePassword} about={copy.savedWhy} on={Boolean(saved)} blocked={(busy || saved == null) && copy.loading} onChange={(on) => void change(on)} />;
}
