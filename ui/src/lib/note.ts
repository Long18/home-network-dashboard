import { gooeyToast } from "goey-toast";
import { errText } from "./format";
import { t } from "./i18n";

/** What just happened, in a toast above the dock. */
export function say(title: string) {
  gooeyToast.success(title, { duration: 2200 });
}

/** The toast opens up to show the reason, and stays long enough to read it. */
export function sayProblem(e: unknown, title = t(document.documentElement.lang === "vi" ? "vi" : "en").failed) {
  gooeyToast.error(title, { description: errText(e), duration: 7000 });
}
