import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

function boot() {
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}

// harness de screenshots/dev sem backend (vite com VITE_MOCK=1)
if (import.meta.env.VITE_MOCK === "1") {
  import("./mocks").then(boot);
} else {
  boot();
}