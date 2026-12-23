import React from "react";
import ReactDOM from "react-dom/client";
import App from "./app/AppShell";
import { ToastProvider } from "./app/ToastProvider";
import { QuickBarWindow } from "./features/quickbar/QuickBarWindow";
import "./styles/index.css";

const params = new URLSearchParams(window.location.search);
const isQuickBar = params.get("window") === "quickbar";

if (isQuickBar) {
  document.documentElement.dataset.window = "quickbar";
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {isQuickBar ? (
      <QuickBarWindow />
    ) : (
      <ToastProvider>
        <App />
      </ToastProvider>
    )}
  </React.StrictMode>,
);
