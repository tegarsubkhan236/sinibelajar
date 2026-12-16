import { useCallback, useEffect, useState } from "react";
import {
  api,
  onJobFinished,
  onJobProgress,
  type JobProgress,
  type Step,
  type ToolStatus,
} from "./api";
import { SettingsDialog } from "./components/SettingsDialog";
import { ChannelPage } from "./pages/ChannelPage";
import { Library } from "./pages/Library";
import { ProjectPage } from "./pages/ProjectPage";
import { WorkspacePage } from "./pages/WorkspacePage";
import "./App.css";

export type View =
  | { page: "library" }
  | { page: "channel" }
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

  return (
    <div className="app">
      <header className="topbar">
        <button className="wordmark" onClick={() => setView({ page: "library" })}>
          SiniBelajar
        </button>
        <div className="topbar-actions">
          <button className="btn btn-quiet" onClick={() => setView({ page: "channel" })}>
            Channel
          </button>
          <button className="btn btn-quiet" onClick={() => setSettingsOpen(true)}>
            Pengaturan
          </button>
        </div>
      </header>

      {missing.length > 0 && (
        <div className="banner" role="alert">
          <strong>Ada alat yang belum siap.</strong>{" "}
          {missing.map((t) => `${t.name}: ${t.hint}`).join(" ")}
        </div>
      )}

      <main className="page">
        {view.page === "library" && <Library go={setView} />}
        {view.page === "channel" && <ChannelPage go={setView} />}
        {view.page === "workspace" && <WorkspacePage key={view.ws} ws={view.ws} go={setView} />}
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

      <SettingsDialog open={settingsOpen} tools={tools} onClose={() => setSettingsOpen(false)} />
    </div>
  );
}

export default App;
