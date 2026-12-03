import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/inter";
import "./theme/tokens.css";
import "./theme/base.css";
import "./screens/screen.css";
import { App } from "./App";
import { InputProvider } from "./input/InputProvider";

// A console has no context menu.
window.addEventListener("contextmenu", (event) => event.preventDefault());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <InputProvider>
      <App />
    </InputProvider>
  </StrictMode>,
);
