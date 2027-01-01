import { invoke as call } from "@tauri-apps/api/core";
import english from "./english.json";

// The Rust side writes its messages in Vietnamese. In English they are translated here, in one place,
// so old entries in the saved log change language too. A Rust test keeps english.json complete.
const ACCENT = /[À-ỹ]/;
const exact = new Map<string, string>();
const patterns: [RegExp, string][] = [];
for (const [from, to] of Object.entries(english)) {
  if (!from.includes("{")) { exact.set(from, to); continue; }
  const names: string[] = [];
  const source = from.split(/(\{\w*\})/).map((part, i) => {
    if (i % 2 === 0) return part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    names.push(part);
    return "([\\s\\S]+?)";
  }).join("");
  // `{}` is filled in order, a named one by its name.
  patterns.push([new RegExp(`^${source}$`), to.replace(/\{\w*\}/g, (hole) => { const i = names.indexOf(hole); names[i] = ""; return `$${i + 1}`; })]);
}
// The most specific first: "{mac} đang rớt mạng" would also fit "{name} rớt mạng".
patterns.sort((a, b) => b[0].source.length - a[0].source.length);

export function toEnglish(text: string): string {
  if (!ACCENT.test(text)) return text;
  const known = exact.get(text);
  if (known) return known;
  for (const [from, to] of patterns) {
    const found = from.exec(text);
    // What fills a hole can be another message.
    if (found) return to.replace(/\$(\d)/g, (_, i) => toEnglish(found[Number(i)]));
  }
  return text;
}

function translate(value: unknown): unknown {
  if (typeof value === "string") return toEnglish(value);
  if (Array.isArray(value)) return value.map(translate);
  if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, translate(v)]));
  return value;
}

/** Errors arrive as JSON text with the message inside. */
function translateError(e: unknown) {
  const raw = e instanceof Error ? e.message : String(e);
  try { return JSON.stringify(translate(JSON.parse(raw))); } catch { return toEnglish(raw); }
}

/** The only way to the Rust side. */
export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const english = () => document.documentElement.lang !== "vi";
  try {
    const data = await call<T>(cmd, args);
    return english() ? (translate(data) as T) : data;
  } catch (e) {
    throw english() ? translateError(e) : e;
  }
}
