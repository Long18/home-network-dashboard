import { motion } from "motion/react";
import { useLook } from "../lib/look";

const R = 30;
const CELLS = 20;

/** A ring in Modern, a row of cells in Space and TUI. */
export function Meter({ percent, label }: { percent?: number | null; label: string }) {
  const { style } = useLook();
  const part = (percent ?? 0) / 100;
  const text = percent == null ? "—" : `${percent}%`;
  if (style !== "modern") {
    return (
      <span className="cells-box" role="img" aria-label={`${label}: ${text}`}>
        <span>{text}</span>
        <span className="cells">
          {Array.from({ length: CELLS }, (_, i) => (
            <span key={i} data-on={i < Math.round(part * CELLS)} style={{ transitionDelay: `${i * 14}ms` }} />
          ))}
        </span>
      </span>
    );
  }
  return (
    <svg className="ring" viewBox="0 0 72 72" role="img" aria-label={`${label}: ${text}`}>
      <circle cx="36" cy="36" r={R} />
      <motion.circle
        className="ring-fill"
        data-hot={part >= 0.85}
        cx="36"
        cy="36"
        r={R}
        transform="rotate(-90 36 36)"
        initial={{ pathLength: 0 }}
        animate={{ pathLength: part }}
        transition={{ duration: 0.9, ease: [0.2, 0.9, 0.3, 1], delay: 0.25 }}
      />
      <text x="36" y="40.5" textAnchor="middle">
        {text}
      </text>
    </svg>
  );
}
