import { useEffect, useRef } from "react";
import { Field } from "../lib/field";
import { useLook } from "../lib/look";

/** See lib/field.ts. It listens to the whole window, so it also answers when the pointer is between cards. */
export function Backdrop({ lines }: { lines: string[] }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { style, colour, mode, motion } = useLook();
  const text = lines.join("\n");

  useEffect(() => {
    if (!canvas.current) return;
    const still = !motion || matchMedia("(prefers-reduced-motion: reduce)").matches;
    const keepOut = () =>
      [...document.querySelectorAll(".hero, .cards .card, .dock, .note")].map((element) => {
        const { left, top, right, bottom } = element.getBoundingClientRect();
        return { left: left - 8, top: top - 6, right: right + 8, bottom: bottom + 6 };
      });
    const field = new Field(canvas.current, text.split("\n"), keepOut, still);
    const move = (e: PointerEvent) => field.point(e.clientX, e.clientY);
    const tap = (e: PointerEvent) => field.tap(e.clientX, e.clientY);
    const leave = () => field.leave();
    const redraw = () => field.wake();
    addEventListener("pointermove", move);
    addEventListener("pointerdown", tap);
    document.documentElement.addEventListener("pointerleave", leave);
    addEventListener("resize", redraw);
    // The cards are still rising when this starts, so it draws again once they have landed.
    const settled = setTimeout(redraw, 950);
    redraw();
    return () => {
      field.stop();
      clearTimeout(settled);
      removeEventListener("pointermove", move);
      removeEventListener("pointerdown", tap);
      document.documentElement.removeEventListener("pointerleave", leave);
      removeEventListener("resize", redraw);
    };
  }, [text, style, colour, mode, motion]);

  return <canvas ref={canvas} className="backdrop" aria-hidden="true" />;
}
