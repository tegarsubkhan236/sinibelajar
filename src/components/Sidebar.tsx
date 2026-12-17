import type { ToolStatus, Workspace } from "../api";
import type { Go, View } from "../App";

interface Props {
  view: View;
  workspaces: Workspace[];
  toolsMissing: ToolStatus[];
  go: Go;
  openSettings: () => void;
}

export function Sidebar({ view, workspaces, toolsMissing, go, openSettings }: Props) {
  const activeWs = view.page === "workspace" || view.page === "project" ? view.ws : null;
  const missingTitle = toolsMissing.map((t) => `${t.name}: ${t.hint}`).join("\n");
  return (
    <aside className="sidebar">
      <button className="brand" onClick={() => go({ page: "library" })}>
        <span className="brand-mark" aria-hidden="true" />
        SiniBelajar
      </button>
      <nav aria-label="Navigasi utama" className="nav">
        <button
          className={`nav-item${view.page === "library" ? " on" : ""}`}
          onClick={() => go({ page: "library" })}
        >
          Beranda
        </button>
        <div className="nav-group">Workspace</div>
        {workspaces.map((w) => (
          <button
            key={w.id}
            className={`nav-item nav-sub${activeWs === w.id ? " on" : ""}`}
            title={w.name}
            onClick={() => go({ page: "workspace", ws: w.id })}
          >
            <span className="ellipsis">{w.name}</span>
          </button>
        ))}
        {workspaces.length === 0 && <div className="nav-empty">Belum ada workspace</div>}
        <div className="nav-group">Lainnya</div>
        <button
          className={`nav-item${view.page === "channel" ? " on" : ""}`}
          onClick={() => go({ page: "channel" })}
        >
          Channel
        </button>
        <button
          className={`nav-item${view.page === "assets" ? " on" : ""}`}
          onClick={() => go({ page: "assets" })}
        >
          Pustaka aset
        </button>
        <button className="nav-item" onClick={openSettings}>
          Pengaturan
        </button>
      </nav>
      <button
        className={`tool-status${toolsMissing.length > 0 ? " warn" : ""}`}
        title={missingTitle || undefined}
        onClick={openSettings}
      >
        <span className="tool-dot" aria-hidden="true" />
        {toolsMissing.length > 0 ? `${toolsMissing.length} alat belum siap` : "Semua alat siap"}
      </button>
    </aside>
  );
}
