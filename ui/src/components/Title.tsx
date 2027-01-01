import { useEffect, useState } from "react";
import { decode } from "../lib/decode";
import { useLook } from "../lib/look";

/** A heading that arrives the way its style does: it fades in Modern, decodes in Space, is typed in TUI. */
export function Title({ text, big = false }: { text: string; big?: boolean }) {
  const { style, motion } = useLook();
  const still = !motion || style === "modern" || matchMedia("(prefers-reduced-motion: reduce)").matches;
  const [k, setK] = useState(still ? 1 : 0);

  useEffect(() => {
    if (still) {
      setK(1);
      return;
    }
    const start = performance.now();
    const length = 180 + Math.min(text.length, 30) * 14;
    let frame = 0;
    const step = (now: number) => {
      const next = Math.min((now - start) / length, 1);
      setK(next);
      if (next < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [text, still]);

  const shown = style === "tui" ? text.slice(0, Math.ceil(k * text.length)).padEnd(text.length) : decode(text, k);
  return (
    <h1 className={big ? "title big" : "title"} aria-label={text}>
      <span aria-hidden="true">{still ? text : shown}</span>
    </h1>
  );
}
