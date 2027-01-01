import { motion } from "motion/react";
import type { ReactNode } from "react";

interface Props {
  title: string;
  note?: string;
  order?: number;
  className?: string;
  /** Where the title leads. */
  onOpen?: () => void;
  children: ReactNode;
}

/** A panel that rises into place. `order` makes the panels of a page follow each other. */
export function Card({ title, note, order = 0, className = "", onOpen, children }: Props) {
  const text = note ? `${title} · ${note}` : title;
  return (
    <motion.section
      className={`card ${className}`}
      initial={{ opacity: 0, scale: 0.94, y: 36 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      transition={{ duration: 0.62, ease: [0.2, 0.9, 0.3, 1], delay: order * 0.06 }}
    >
      <h2>
        {onOpen ? (
          <button type="button" className="text-button" onClick={onOpen}>
            {text}
          </button>
        ) : (
          text
        )}
      </h2>
      <div className="card-body">{children}</div>
    </motion.section>
  );
}
