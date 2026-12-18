import React from "react";
import ReactDOM from "react-dom/client";
import App from "./app/AppShell";
import { QuickBarWindow } from "./features/quickbar/QuickBarWindow";
import "./styles/index.css";

const params = new URLSearchParams(window.location.search);
const isQuickBar = params.get("window") === "quickbar";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {isQuickBar ? <QuickBarWindow /> : <App />}
  </React.StrictMode>,
);
