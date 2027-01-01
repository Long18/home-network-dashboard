import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { useApp } from "../lib/app";
import { putCache } from "../lib/cache";
import { errText } from "../lib/format";
import { NETWORK_ARGS, type FoundRouter, type Network, type RouterConfig, type RouterNode } from "../lib/types";
import { Button } from "./Button";
import { Toggle } from "./Controls";
import { Dialog } from "./Dialog";

const BLANK: RouterConfig = { id: "", name: "", url: "", kind: "zte", username: "admin", parent: "main", mac: "" };

/** Adds a router from a scan or by hand, or edits one that is already here. */
export function RouterForm({ config, network, onClose }: { config: RouterConfig | null; network: Network; onClose: () => void }) {
  const { copy } = useApp();
  const [form, setForm] = useState<RouterConfig>(config ?? BLANK);
  const [password, setPassword] = useState("");
  const [remember, setRemember] = useState(!config?.sessionOnly);
  const [manual, setManual] = useState(Boolean(config));
  const [found, setFound] = useState<FoundRouter[]>([]);
  const [scanning, setScanning] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  /** Only the newest scan may fill the form. */
  const scanId = useRef(0);

  const choose = (r: FoundRouter) => {
    setPassword("");
    setForm((f) => ({
      ...f, name: r.name, url: r.url, kind: r.kind, parent: r.parent || "main",
      username: ["", "admin", "root"].includes(f.username) ? (r.kind === "openwrt" ? "root" : "admin") : f.username,
    }));
  };
  const scan = async () => {
    const id = ++scanId.current;
    setScanning(true);
    setFound([]);
    setError("");
    try {
      const rows = await invoke<FoundRouter[]>("scan_secondary_routers");
      if (id !== scanId.current) return;
      setFound(rows);
      if (rows.length) choose(rows[0]);
    } catch (e) {
      if (id === scanId.current) setError(errText(e));
    } finally {
      if (id === scanId.current) setScanning(false);
    }
  };
  useEffect(() => {
    if (!config) void scan();
    return () => { scanId.current++; };
  }, []);

  const switchWay = () => {
    scanId.current++;
    setScanning(false);
    setManual(!manual);
    if (manual) { setForm(BLANK); void scan(); }
  };
  const save = async (close: () => void) => {
    setSaving(true);
    setError("");
    try {
      const next = await invoke<Network>("save_secondary_router", { input: { router: form, password, remember } });
      putCache("get_unified_network", next, NETWORK_ARGS);
      setSaving(false);
      close();
    } catch (e) {
      setError(errText(e));
      setSaving(false);
    }
  };

  // A router cannot hang off itself or off something below it.
  const parents = network.nodes.filter((n) => {
    if (!form.id) return true;
    const seen = new Set<string>();
    let current: RouterNode | undefined = n;
    while (current && !seen.has(current.id)) {
      if (current.id === form.id || current.source === form.id) return false;
      seen.add(current.id);
      const parent: string = current.parent;
      current = network.nodes.find((x) => x.id === parent);
    }
    return true;
  });
  const login = form.kind !== "ping" && (manual || Boolean(form.url));

  return (
    <Dialog title={config ? copy.editRouter : copy.addRouter} closeLabel={copy.close} locked={saving} onClose={onClose}>
      {(close) => (
        <form className="stack" onSubmit={(e) => { e.preventDefault(); void save(close); }}>
          {manual ? (
            <>
              <label className="field"><span>{copy.routerKind}</span>
                <select value={form.kind} onChange={(e) => setForm({ ...form, kind: e.target.value, username: e.target.value === "openwrt" && form.username === "admin" ? "root" : form.username })}>
                  <option value="zte">ZTE H196A</option><option value="huawei">Huawei</option><option value="openwrt">OpenWrt</option><option value="ping">{copy.otherRouter}</option>
                </select>
              </label>
              <label className="field"><span>{copy.displayName}</span><input value={form.name} maxLength={80} placeholder="ZTE UC" onChange={(e) => setForm({ ...form, name: e.target.value })} /></label>
              <label className="field"><span>{copy.routerAddress}</span><input required value={form.url} placeholder={form.kind === "zte" ? "https://192.168.2.253" : "192.168.1.2"} onChange={(e) => setForm({ ...form, url: e.target.value })} /></label>
              <label className="field"><span>{copy.uplink}</span>
                <select value={form.parent} onChange={(e) => setForm({ ...form, parent: e.target.value })}>{parents.map((n) => <option key={n.id} value={n.id}>{n.name} · {n.ip}</option>)}</select>
              </label>
            </>
          ) : (
            <>
              <p className="quiet" role="status">{scanning ? copy.scanning : found.length ? copy.pickRouter : copy.noneFound}</p>
              {scanning && <div className="waiting" aria-hidden="true"><span /><span /></div>}
              {found.length > 0 && (
                <div className="sheet-list" role="radiogroup" aria-label={copy.pickRouter}>
                  {found.map((r) => (
                    <button key={r.ip} type="button" role="radio" className="row" aria-checked={form.url === r.url} data-active={form.url === r.url} onClick={() => choose(r)}>
                      <span className="dot" data-status={form.url === r.url ? "ok" : undefined} />
                      <span className="row-name">{r.name}</span>
                      <span className="row-end">{r.ip}{r.kind === "ping" && ` · ${copy.pingOnly}`}</span>
                    </button>
                  ))}
                </div>
              )}
            </>
          )}
          {login && (
            <>
              <label className="field"><span>{copy.username}</span><input required autoComplete="username" autoCapitalize="none" value={form.username} onChange={(e) => setForm({ ...form, username: e.target.value })} /></label>
              <label className="field"><span>{copy.password}</span><input type="password" autoComplete="current-password" required={!form.id} value={password} placeholder={form.id ? copy.keepPassword : ""} onChange={(e) => setPassword(e.target.value)} /></label>
              <div className="sheet-list"><Toggle name={copy.savePassword} about={remember ? copy.savedWhy : copy.sessionWhy} on={remember} onChange={setRemember} /></div>
            </>
          )}
          {form.kind === "ping" && <p className="quiet">{copy.warnPing}</p>}
          {error && <p className="problem" role="alert">{error}</p>}
          <div className="sheet-buttons">
            {!manual && <Button working={scanning} onClick={() => void scan()}>{copy.scanAgain}</Button>}
            <Button strong submit working={saving} blocked={!manual && !form.url && copy.pickRouter}>{copy.connect}</Button>
          </div>
          {!config && <button type="button" className="text-button" onClick={switchWay}>{manual ? copy.scanInstead : copy.typeAddress}</button>}
        </form>
      )}
    </Dialog>
  );
}
