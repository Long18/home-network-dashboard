import { motion } from "motion/react";
import type { KeyboardEvent } from "react";
import { PAGES, type Page } from "../lib/app";
import type { Copy } from "../lib/i18n";
import { useLook } from "../lib/look";
import { Icon } from "./Icon";

interface Props { copy: Copy; page: Page; waiting: Partial<Record<Page, boolean>>; onPick: (page: Page) => void; onSearch: () => void }

/** The way around the app. Arrow keys move along it, as in the ARIA tabs pattern. */
export function Dock({ copy, page, waiting, onPick, onSearch }: Props) {
  const { style } = useLook();
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    const next = step && PAGES[(PAGES.indexOf(page) + step + PAGES.length) % PAGES.length];
    if (!next) return;
    onPick(next);
    document.getElementById(`tab-${next}`)?.focus();
  };
  return (
    <nav className="dock" aria-label={copy.pages}>
      <div className="dock-tabs" role="tablist" aria-label={copy.pages} onKeyDown={onKeyDown}>
        {PAGES.map((id, index) => (
          <button
            key={id}
            id={`tab-${id}`}
            type="button"
            role="tab"
            aria-label={waiting[id] ? `${copy[id]}, ${copy.waiting}` : copy[id]}
            aria-selected={id === page}
            aria-controls="page"
            tabIndex={id === page ? 0 : -1}
            title={copy[id]}
            onClick={() => onPick(id)}
          >
            {id === page && <motion.span layoutId="dock-thumb" className="dock-thumb" transition={{ duration: 0.34, ease: [0.2, 0.9, 0.3, 1] }} />}
            <span className="dock-face">
              <Icon name={id} />
              {style !== "modern" && <span className="dock-word">{style === "tui" ? `${index + 1}.${copy[id]}` : copy[id]}</span>}
            </span>
            {waiting[id] && <span className="dock-dot" />}
          </button>
        ))}
      </div>
      <button type="button" aria-label={copy.search} title={`${copy.search} ⌘K`} onClick={onSearch}>
        <span className="dock-face"><Icon name="search" /></span>
      </button>
    </nav>
  );
}
