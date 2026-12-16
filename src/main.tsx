import "@fontsource-variable/inter";
import React from "react";
import ReactDOM from "react-dom/client";
import App, { type View } from "./App";

async function boot() {
  let initialView: View | undefined;
  // Dev only: ?mock=full|empty|offline&view=... runs the UI without the Tauri shell.
  if (import.meta.env.DEV) {
    const scenario = new URLSearchParams(location.search).get("mock");
    if (scenario === "full" || scenario === "empty" || scenario === "offline") {
      const mock = await import("./dev/mockTauri");
      mock.installMock(scenario);
      initialView = mock.devRoute() ?? undefined;
    }
  }
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <App initialView={initialView} />
    </React.StrictMode>,
  );
}

void boot();
