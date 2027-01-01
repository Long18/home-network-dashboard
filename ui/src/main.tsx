import "@fontsource-variable/jetbrains-mono";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { ProblemBoundary } from "./components/Problem";
import "goey-toast/styles.css";
import "./design/tokens.css";
import "./design/base.css";
import "./design/components.css";
import "./design/pages.css";
import "./design/styles.css";
import { startLook } from "./lib/look";

startLook();
createRoot(document.querySelector("#app")!).render(
  <StrictMode>
    <ProblemBoundary>
      <App />
    </ProblemBoundary>
  </StrictMode>,
);
