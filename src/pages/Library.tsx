import { useCallback, useEffect, useMemo, useState } from "react";
import {
  api,
  errorText,
  type ChannelReport,
  type JobProgress,
  type Project,
  type Workspace,
} from "../api";
import type { Go } from "../App";
import { useConfirm } from "../components/ConfirmDialog";
import { PipelineDots, StatCard, StatusPill } from "../components/ui";
import { channelTotals, pipelineCells, projectStatus, sortByAttention } from "../lib/pipeline";

// The storytelling style itself (hook, "kamu", problem then fix, short sentences) is added by
// the app (narration.rs GAYA_CERITA); these rules only say who watches and how long it runs.
const DEFAULT_NARRATION_RULES =
  "Penonton umum di YouTube yang belum tahu topiknya. Total sekitar dua menit.";

const nf = new Intl.NumberFormat("id-ID");

interface Loaded {
  workspaces: Workspace[];
  projects: { ws: Workspace; project: Project }[];
  /** null when YouTube could not be reached (offline, not signed in). */
  channel: ChannelReport | null;
}

interface Props {
  go: Go;
  job: JobProgress | null;
  tick: number;
  /** A workspace was deleted: the side menu reloads its list. */
  onDeleted: () => void;
}

export function Library({ go, job, tick, onDeleted }: Props) {
  const [data, setData] = useState<Loaded | null>(null);
  const [confirm, confirmDialog] = useConfirm();
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const workspaces = await api.listWorkspaces();
      const [lists, channel] = await Promise.all([
        Promise.allSettled(workspaces.map((w) => api.listProjects(w.id))),
        api.listChannelVideos().then(
          (r) => r,
          () => null,
        ),
      ]);
      // A workspace whose project list fails (folder gone) is skipped; the others still show.
      const projects = workspaces.flatMap((ws, i) => {
        const r = lists[i];
        return r.status === "fulfilled" ? r.value.map((project) => ({ ws, project })) : [];
      });
      setData({ workspaces, projects, channel });
    } catch (e) {
      setError(errorText(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load, tick]);

  async function create() {
    const trimmed = name.trim();
    if (!trimmed) return;
    setError(null);
    try {
      const ws = await api.saveWorkspace({
        id: "",
        name: trimmed,
        narration_rules: DEFAULT_NARRATION_RULES,
        visual_rules: "",
        caption_rules: "",
        language: "Indonesia",
        aspect: "16:9",
        voice_id: "",
        dialogue: false,
      });
      setName("");
      setCreating(false);
      go({ page: "workspace", ws: ws.id });
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function removeWorkspace(ws: Workspace) {
    const count = data?.projects.filter((p) => p.ws.id === ws.id).length ?? 0;
    const yes = await confirm({
      title: "Hapus workspace?",
      message: (
        <p>
          Workspace <strong>{ws.name}</strong> beserta {count} project dan aktornya dihapus dari komputer
          ini. Video yang sudah ada di YouTube tidak ikut terhapus.
        </p>
      ),
      confirmLabel: "Hapus workspace",
      danger: true,
    });
    if (!yes) return;
    setError(null);
    try {
      await api.deleteWorkspace(ws.id);
      onDeleted();
      await load();
    } catch (e) {
      setError(errorText(e));
    }
  }

  const rows = useMemo(
    () =>
      sortByAttention(
        (data?.projects ?? []).map(({ ws, project }) => ({
          ws,
          project,
          name: project.name,
          running: job && job.project === project.id && job.workspace === ws.id ? job.step : null,
        })),
      ),
    [data, job],
  );

  const totals = data?.channel ? channelTotals(data.channel.rows) : null;
  const num = (n: number | null | undefined) => (n === null || n === undefined ? "–" : nf.format(n));

  return (
    <>
      <div className="page-head">
        <h1>Beranda</h1>
        <button className="btn btn-primary" onClick={() => setCreating((c) => !c)}>
          Workspace baru
        </button>
      </div>

      {creating && (
        <form
          className="card pad inline-form"
          onSubmit={(e) => {
            e.preventDefault();
            void create();
          }}
        >
          <label className="sr-only" htmlFor="new-ws">
            Nama workspace
          </label>
          <input
            id="new-ws"
            autoFocus
            value={name}
            placeholder="Nama workspace, misalnya IPA SMP"
            onChange={(e) => setName(e.target.value)}
          />
          <button className="btn btn-primary" type="submit" disabled={!name.trim()}>
            Buat workspace
          </button>
        </form>
      )}

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      <div className="stat-grid">
        <StatCard label="Workspace" value={num(data?.workspaces.length ?? 0)} />
        <StatCard label="Project" value={num(data?.projects.length ?? 0)} />
        <StatCard label="Video terunggah" value={num(totals?.uploaded)} />
        <StatCard label="Total views" value={num(totals?.views)} />
      </div>

      {data && data.workspaces.length === 0 ? (
        <div className="card pad empty-card">
          <p>Belum ada workspace. Buat satu untuk mulai.</p>
          <button className="btn btn-primary" onClick={() => setCreating(true)}>
            Workspace baru
          </button>
        </div>
      ) : (
        <div className="card">
          <div className="card-head">Project</div>
          {data && rows.length === 0 ? (
            <p className="pad muted">
              Belum ada project. Buka sebuah workspace dari menu kiri, lalu buat project di sana.
            </p>
          ) : (
            <table className="table table-projects">
              <thead>
                <tr>
                  <th>Project</th>
                  <th>Workspace</th>
                  <th>Pipeline</th>
                  <th>Status</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => {
                  const status = projectStatus(r.project, r.running);
                  const open = () => go({ page: "project", ws: r.ws.id, project: r.project.id });
                  return (
                    <tr key={`${r.ws.id}/${r.project.id}`} className="click" onClick={open}>
                      <td className="cell-name">
                        <button
                          className="link"
                          title={r.project.name}
                          onClick={(e) => {
                            e.stopPropagation();
                            open();
                          }}
                        >
                          {r.project.name}
                        </button>
                      </td>
                      <td className="cell-ws" title={r.ws.name}>
                        {r.ws.name}
                      </td>
                      <td>
                        <PipelineDots cells={pipelineCells(r.project, r.running)} />
                      </td>
                      <td>
                        <StatusPill tone={status.tone}>{status.label}</StatusPill>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      )}

      {data && data.workspaces.length > 0 && (
        <div className="card">
          <div className="card-head">Workspace</div>
          <table className="table table-compact">
            <tbody>
              {data.workspaces.map((w) => {
                const count = data.projects.filter((p) => p.ws.id === w.id).length;
                const running = job !== null && job.workspace === w.id;
                return (
                  <tr key={w.id}>
                    <td className="cell-name">
                      <button className="link" title={w.name} onClick={() => go({ page: "workspace", ws: w.id })}>
                        {w.name}
                      </button>
                      <small className="muted">
                        {count} project · {w.aspect === "9:16" ? "Shorts 9:16" : w.aspect}
                      </small>
                    </td>
                    <td className="cell-act">
                      <button
                        className="btn btn-quiet btn-danger-quiet"
                        disabled={running}
                        title={running ? "Tunggu proses di workspace ini selesai" : undefined}
                        onClick={() => void removeWorkspace(w)}
                      >
                        Hapus
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
      {confirmDialog}
    </>
  );
}
