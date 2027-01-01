import { useState } from "react";
import { PAGES, sectionsOf, useApp } from "../lib/app";
import { cached } from "../lib/cache";
import { clientKey, deviceKind, has, kindOf, known, nameOf, same } from "../lib/format";
import { NETWORK_ARGS, type Network } from "../lib/types";
import { Dialog } from "./Dialog";
import { Icon, type IconName } from "./Icon";

interface Item { key: string; icon: IconName; label: string; about?: string; run: () => void }

/** Jump to a page, a part of the router, or a device. */
export function Palette({ onClose }: { onClose: () => void }) {
  const { copy, snap, devices, go, open } = useApp();
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  // Devices behind the other routers, when the network has been read.
  const others = (cached<Network>("get_unified_network", NETWORK_ARGS)?.data.clients ?? []).filter((c) => !devices.some((d) => same(d.mac, c.mac)));
  const items: Item[] = [
    ...PAGES.filter((id) => has(copy[id], query)).map((id) => ({ key: id, icon: id, label: copy[id], run: () => go(id) })),
    ...sectionsOf(snap).filter((id) => has(copy[id], query)).map((id) => ({ key: `router-${id}`, icon: "router" as const, label: copy[id], about: copy.router, run: () => go("router", id) })),
    ...(query.trim() ? devices.filter((d) => has(`${nameOf(d)} ${d.ip} ${d.mac}`, query)).slice(0, 12).map((d) => ({ key: d.mac, icon: deviceKind(d), label: nameOf(d), about: d.ip, run: () => open(d.mac) })) : []),
    ...(query.trim() ? others.filter((c) => has(`${c.name} ${c.ip} ${c.mac}`, query)).slice(0, 12).map((c) => ({ key: clientKey(c), icon: kindOf(c.mac, c.name), label: known(c.name) || c.ip || c.mac, about: c.ip, run: () => open(clientKey(c)) })) : []),
  ];
  const pick = (item?: Item) => { if (item) { onClose(); item.run(); } };
  return (
    <Dialog title={copy.search} closeLabel={copy.close} onClose={onClose}>
      {() => (
        <>
          <label className="search">
            <Icon name="search" size={18} />
            <input
              data-first
              value={query}
              placeholder={copy.searchAll}
              aria-label={copy.searchAll}
              onChange={(e) => { setQuery(e.target.value); setAt(0); }}
              onKeyDown={(e) => {
                const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
                if (step) { e.preventDefault(); setAt((v) => Math.max(0, Math.min(items.length - 1, v + step))); }
                if (e.key === "Enter" && !e.nativeEvent.isComposing) { e.preventDefault(); pick(items[at]); }
              }}
            />
          </label>
          <div className="sheet-list">
            {items.map((item, i) => (
              <button key={item.key} type="button" className="row" data-active={i === at} ref={(n) => { if (i === at) n?.scrollIntoView({ block: "nearest" }); }} onClick={() => pick(item)}>
                <Icon name={item.icon} size={18} />
                <span className="row-name">{item.label}</span>
                {item.about && <span className="row-end">{item.about}</span>}
              </button>
            ))}
            {!items.length && <p className="none">{copy.empty}</p>}
          </div>
        </>
      )}
    </Dialog>
  );
}
