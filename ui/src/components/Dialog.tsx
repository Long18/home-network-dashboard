import { motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useApp, type Confirm } from "../lib/app";
import { invalidateCache } from "../lib/cache";
import { errText } from "../lib/format";
import { Button } from "./Button";
import { Icon } from "./Icon";

const settle = [0.2, 0.9, 0.3, 1] as const;
/** As long as the way out below. */
const LEAVE_MS = 300;

interface Props {
  title: ReactNode;
  closeLabel: string;
  onClose: () => void;
  /** Work is running, so it stays open. */
  locked?: boolean;
  /** `close` plays the way out first. */
  children: (close: () => void) => ReactNode;
}

/** Always in the middle of the window. It opens as a small bar that grows wide, then tall. */
export function Dialog({ title, closeLabel, onClose, locked, children }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [leaving, setLeaving] = useState(false);
  const close = () => { if (!locked) setLeaving(true); };

  useLayoutEffect(() => {
    const element = dialog.current;
    element?.showModal();
    // By itself the browser may pick the scrolling area instead of the field.
    element?.querySelector<HTMLElement>("[data-first]")?.focus();
    // Closing it, and not only removing it, gives the focus back to where it was.
    return () => element?.close();
  }, []);

  // By the clock and not by the animation, which stands still while the window is covered.
  const gone = useRef(onClose);
  gone.current = onClose;
  useEffect(() => {
    if (!leaving) return;
    const id = setTimeout(() => gone.current(), LEAVE_MS);
    return () => clearTimeout(id);
  }, [leaving]);

  return (
    <dialog
      ref={dialog}
      className="dialog"
      data-leaving={leaving}
      aria-labelledby="dialog-title"
      onCancel={(e) => { e.preventDefault(); close(); }}
      onPointerDown={(e) => { if (e.target === dialog.current) close(); }}
    >
      <motion.div
        className="sheet"
        initial={{ width: 160, height: 46, opacity: 0 }}
        animate={leaving ? { width: 160, height: 46, opacity: 0 } : { width: "min(540px, 100%)", height: "auto", opacity: 1 }}
        transition={
          leaving
            ? { height: { duration: 0.2, ease: settle }, width: { duration: 0.2, delay: 0.08, ease: settle }, opacity: { duration: 0.12, delay: 0.18 } }
            : { opacity: { duration: 0.12 }, width: { duration: 0.28, delay: 0.05, ease: settle }, height: { duration: 0.36, delay: 0.17, ease: settle } }
        }
      >
        <motion.div className="sheet-body" initial={{ opacity: 0 }} animate={{ opacity: leaving ? 0 : 1 }} transition={leaving ? { duration: 0.08 } : { duration: 0.22, delay: 0.3 }}>
          <h2 id="dialog-title">{title}</h2>
          {children(close)}
        </motion.div>
        <button type="button" className="sheet-close" aria-label={closeLabel} onClick={close}>
          <Icon name="close" size={18} />
        </button>
      </motion.div>
    </dialog>
  );
}

/** Every change to the router or the app's own list passes through here. */
export function ConfirmDialog({ confirm, onClose, onDone }: { confirm: Confirm; onClose: () => void; onDone: () => void }) {
  const { copy } = useApp();
  const [running, setRunning] = useState(false);
  const [error, setError] = useState("");
  const run = async () => {
    setRunning(true);
    setError("");
    try {
      await confirm.run();
      onDone();
    } catch (e) {
      setError(errText(e));
      setRunning(false);
    } finally {
      // Part of it may have gone through, so nothing read before counts any more.
      invalidateCache();
    }
  };
  return (
    <Dialog title={confirm.title} closeLabel={copy.close} locked={running} onClose={onClose}>
      {(close) => (
        <>
          {confirm.body && <p className="quiet">{confirm.body}</p>}
          {error && <p className="problem" role="alert">{copy.failed}: {error}</p>}
          <div className="sheet-buttons">
            <Button blocked={running && copy.running} onClick={close}>{copy.cancel}</Button>
            <Button strong danger={confirm.danger} working={running} onClick={() => void run()}>{copy.confirm}</Button>
          </div>
        </>
      )}
    </Dialog>
  );
}
