import { useCallback, useEffect, useState } from "react";
import {
  api,
  onJobFinished,
  onJobProgress,
  type JobProgress,
  type Step,
  type ToolStatus,
  type Workspace,
} from "./api";
import { SettingsDialog } from "./components/SettingsDialog";
import { Sidebar } from "./components/Sidebar";
import { Topbar, type Crumb } from "./components/Topbar";
import { AssetsPage } from "./pages/AssetsPage";
import { ChannelPage } from "./pages/ChannelPage";
import { Library } from "./pages/Library";
import { ProjectPage } from "./pages/ProjectPage";
import { WorkspacePage } from "./pages/WorkspacePage";
import "./App.css";

export type View =
  | { page: "library" }
  | { page: "channel" }
  | { page: "assets" }
  | { page: "workspace"; ws: string }
  | { page: "project"; ws: string; project: string };

export type Go = (view: View) => void;

export type StartJob = (
  ws: string,
  project: string,
  step: Step,
  prompt: string | null,
) => Promise<void>;

/** Tools the app needs today. The render engine is added when the video step exists. */
const REQUIRED_NOW = ["claude", "node", "ffmpeg", "ffprobe", "renderer"];

function App({ initialView }: { initialView?: View }) {
  const [view, setView] = useState<View>(initialView ?? { page: "library" });
  const [job, setJob] = useState<JobProgress | null>(null);
  const [tick, setTick] = useState(0);
  const [tools, setTools] = useState<ToolStatus[]>([]);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [projectName, setProjectName] = useState<string | null>(null);
  // Bumped when a workspace is saved, so the sidebar and breadcrumb show the new name.
  const [wsRev, setWsRev] = useState(0);

  useEffect(() => {
    const unlisten = [
      onJobProgress((e) => setJob(e)),
      onJobFinished(() => {
        setJob(null);
        setTick((t) => t + 1);
      }),
    ];
    return () => {
      unlisten.forEach((p) => void p.then((f) => f()));
    };
  }, []);

  useEffect(() => {
    api.checkTools().then(setTools, () => undefined);
  }, [settingsOpen]);

  // The sidebar lists workspaces; reload after any navigation or finished job (names may change).
  const viewKey = JSON.stringify(view);
  useEffect(() => {
    api.listWorkspaces().then(setWorkspaces, () => undefined);
  }, [viewKey, tick, wsRev]);

  const projectView = view.page === "project" ? view : null;
  useEffect(() => {
    if (!projectView) {
      setProjectName(null);
      return;
    }
    api.listProjects(projectView.ws).then(
      (list) => setProjectName(list.find((p) => p.id === projectView.project)?.name ?? null),
      () => setProjectName(null),
    );
  }, [projectView?.ws, projectView?.project, tick]);

  const startJob: StartJob = useCallback(async (ws, project, step, prompt) => {
    // Set first: a fast failure can emit job-finished before runStep returns.
    setJob({ workspace: ws, project, step, value: 0, message: "Memulai…" });
    try {
      await api.runStep(ws, project, step, prompt);
    } catch (e) {
      setJob(null);
      throw e;
    }
  }, []);

  const missing = tools.filter((t) => !t.ok && REQUIRED_NOW.includes(t.name));

  const home: Crumb = { label: "Beranda", view: { page: "library" } };
  const wsName = (id: string) => workspaces.find((w) => w.id === id)?.name ?? "Workspace";
  const crumbs: Crumb[] =
    view.page === "library"
      ? [{ label: "Beranda" }]
      : view.page === "channel"
        ? [home, { label: "Channel" }]
        : view.page === "assets"
          ? [home, { label: "Pustaka aset" }]
        : view.page === "workspace"
          ? [home, { label: wsName(view.ws) }]
          : [
              home,
              { label: wsName(view.ws), view: { page: "workspace", ws: view.ws } },
              { label: projectName ?? "Project" },
            ];

  return (
    <div className="shell">
      <Sidebar
        view={view}
        workspaces={workspaces}
        toolsMissing={missing}
        go={setView}
        openSettings={() => setSettingsOpen(true)}
      />
      <div className="main">
        <Topbar crumbs={crumbs} job={job} go={setView} />
        <main className="page">
          {view.page === "library" && <Library go={setView} job={job} tick={tick} />}
          {view.page === "channel" && <ChannelPage go={setView} />}
          {view.page === "assets" && <AssetsPage />}
          {view.page === "workspace" && <WorkspacePage key={view.ws} ws={view.ws} go={setView} onSaved={() => setWsRev((n) => n + 1)} />}
          {view.page === "project" && (
            <ProjectPage
              key={view.project}
              ws={view.ws}
              id={view.project}
              go={setView}
              job={job}
              tick={tick}
              startJob={startJob}
            />
          )}
        </main>
      </div>
      <SettingsDialog open={settingsOpen} tools={tools} onClose={() => setSettingsOpen(false)} />
    </div>
  );
}

export default App;
