import { Component, type ReactNode } from "react";
import { t } from "../lib/i18n";

/** Without this, one view that fails to draw leaves an empty window. */
export class ProblemBoundary extends Component<{ children: ReactNode }, { error: unknown }> {
  state = { error: null as unknown };

  static getDerivedStateFromError(error: unknown) {
    return { error };
  }

  render() {
    if (this.state.error === null) return this.props.children;
    const copy = t(document.documentElement.lang === "vi" ? "vi" : "en");
    return (
      <main className="empty" role="alert">
        <h1 className="title">{copy.broken}</h1>
        <pre>{String(this.state.error)}</pre>
        <button type="button" className="button strong" onClick={() => location.reload()}>
          <span>{copy.reload}</span>
        </button>
      </main>
    );
  }
}
