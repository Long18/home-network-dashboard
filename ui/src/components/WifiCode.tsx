import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { encode } from "uqr";
import { useApp } from "../lib/app";
import { errText } from "../lib/format";
import { wifiCode } from "../lib/wifi";
import { Button } from "./Button";
import { Dialog } from "./Dialog";

/** A code guests scan to join. The router does not give out the password, so the owner types it once. */
export function WifiCode({ ssid, onClose }: { ssid: string; onClose: () => void }) {
  const { copy, snap } = useApp();
  /** `null` until the keychain has answered, `undefined` when it has none. */
  const [password, setPassword] = useState<string | null | undefined>(null);
  const [typed, setTyped] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let stop = false;
    invoke<string | null>("wifi_password", { ssid })
      .then((saved) => { if (!stop) setPassword(saved ?? undefined); })
      .catch((e) => { if (!stop) { setPassword(undefined); setError(errText(e)); } });
    return () => { stop = true; };
  }, [ssid]);

  const save = async (next: string | null) => {
    setSaving(true);
    setError("");
    try {
      if (!snap.demo) await invoke("save_wifi_password", { ssid, password: next });
      setPassword(next ?? undefined);
      setTyped("");
    } catch (e) {
      setError(errText(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog title={ssid} closeLabel={copy.close} locked={saving} onClose={onClose}>
      {(close) => (
        <>
          {error && <p className="problem" role="alert">{error}</p>}
          {password === null ? <div className="waiting"><span /><span /></div> : password === undefined ? (
            <form className="stack" onSubmit={(e) => { e.preventDefault(); void save(typed); }}>
              <p className="quiet">{copy.qrAsk}</p>
              <label className="field"><span>{copy.wifiPassword}</span><input data-first type="password" autoComplete="off" required minLength={8} maxLength={63} value={typed} onChange={(e) => setTyped(e.target.value)} /></label>
              <div className="sheet-buttons"><Button strong submit working={saving}>{copy.makeQr}</Button></div>
            </form>
          ) : (
            <>
              <Code text={wifiCode(ssid, password)} label={`${copy.qr} ${ssid}`} />
              <p className="quiet">{copy.qrHow}</p>
              <div className="sheet-buttons">
                <Button working={saving} onClick={() => void save(null)}>{copy.forgetPassword}</Button>
                <Button strong onClick={close}>{copy.close}</Button>
              </div>
            </>
          )}
        </>
      )}
    </Dialog>
  );
}

/** Dark on white in every style: cameras need the contrast and the quiet border. */
function Code({ text, label }: { text: string; label: string }) {
  const { data, size } = encode(text, { ecc: "M", border: 3 });
  const path = data.flatMap((row, y) => row.map((on, x) => (on ? `M${x} ${y}h1v1h-1z` : ""))).join("");
  return <svg className="qr" viewBox={`0 0 ${size} ${size}`} role="img" aria-label={label} shapeRendering="crispEdges"><path d={path} /></svg>;
}
