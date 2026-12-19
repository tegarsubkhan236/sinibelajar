import { useCallback, useEffect, useState } from "react";
import {
  api,
  errorText,
  type Aspect,
  type Project,
  type Workspace,
} from "../api";
import type { Go } from "../App";
import { ActorLibrary } from "../components/ActorLibrary";
import { PipelineDots, StatusPill } from "../components/ui";
import { pipelineCells, projectStatus, stepsDone, usedSteps } from "../lib/pipeline";
import { VoicePicker } from "../components/VoicePicker";
import { useConfirm } from "../components/ConfirmDialog";

const ASPECTS: { value: Aspect; label: string }[] = [
  { value: "16:9", label: "16:9, layar lebar (1280x720)" },
  { value: "9:16", label: "9:16, vertikal untuk Shorts (720x1280)" },
  { value: "1:1", label: "1:1, persegi (720x720)" },
];

export function WorkspacePage({ ws, go, onSaved }: { ws: string; go: Go; onSaved: () => void }) {
  const [saved, setSaved] = useState<Workspace | null>(null);
  const [draft, setDraft] = useState<Workspace | null>(null);
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [confirm, confirmDialog] = useConfirm();
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [savedNote, setSavedNote] = useState(false);
  const [pickedName, setPickedName] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const all = await api.listWorkspaces();
      const found = all.find((w) => w.id === ws) ?? null;
      if (!found) {
        setError("Workspace tidak ditemukan");
        return;
      }
      setSaved(found);
      setDraft(found);
      setProjects(await api.listProjects(ws));
    } catch (e) {
      setError(errorText(e));
    }
  }, [ws]);
  useEffect(() => {
    void load();
  }, [load]);

  const dirty = saved !== null && draft !== null && JSON.stringify(saved) !== JSON.stringify(draft);

  async function saveRules() {
    if (!draft || !draft.name.trim()) return;
    setError(null);
    try {
      const next = await api.saveWorkspace({ ...draft, name: draft.name.trim() });
      setSaved(next);
      setDraft(next);
      onSaved();
      setSavedNote(true);
      setTimeout(() => setSavedNote(false), 2500);
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function addProject() {
    const trimmed = name.trim();
    if (!trimmed) return;
    setError(null);
    try {
      const p = await api.createProject(ws, trimmed);
      setName("");
      go({ page: "project", ws, project: p.id });
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function removeProject(p: Project) {
    const yes = await confirm({
      title: "Hapus project?",
      message: (
        <p>
          Project <strong>{p.name}</strong> dan semua hasilnya (narasi, suara, video, thumbnail) dihapus
          dari komputer ini. Video yang sudah ada di YouTube tidak ikut terhapus.
        </p>
      ),
      confirmLabel: "Hapus project",
      danger: true,
    });
    if (!yes) return;
    try {
      await api.deleteProject(ws, p.id);
      await load();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function removeWorkspace() {
    const yes = await confirm({
      title: "Hapus workspace?",
      message: (
        <p>
          Workspace <strong>{saved?.name ?? "ini"}</strong> beserta {projects?.length ?? 0} project dan
          aktornya dihapus dari komputer ini. Video yang sudah ada di YouTube tidak ikut terhapus.
        </p>
      ),
      confirmLabel: "Hapus workspace",
      danger: true,
    });
    if (!yes) return;
    try {
      await api.deleteWorkspace(ws);
      go({ page: "library" });
    } catch (e) {
      setError(errorText(e));
    }
  }

  function set<K extends keyof Workspace>(key: K, value: Workspace[K]) {
    setDraft((d) => (d ? { ...d, [key]: value } : d));
  }

  return (
    <>
      <div className="page-head">
        <h1>{saved?.name ?? "Workspace"}</h1>
        <button className="btn btn-quiet btn-danger-quiet" onClick={() => void removeWorkspace()}>
          Hapus workspace
        </button>
      </div>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      <div className="ws-grid">
      <div className="card pad ws-rules">
      {draft && (
        <form
          className="rules"
          onSubmit={(e) => {
            e.preventDefault();
            void saveRules();
          }}
        >
          <h2>Aturan prompt</h2>
          <p className="lead">Berlaku untuk semua project di workspace ini.</p>
          <label className="field">
            <span>Nama workspace</span>
            <input value={draft.name} onChange={(e) => set("name", e.target.value)} />
          </label>
          <label className="field">
            <span>Aturan narasi</span>
            <textarea
              rows={5}
              value={draft.narration_rules}
              onChange={(e) => set("narration_rules", e.target.value)}
            />
            <small>
              Gaya bahasa, panjang video, dan siapa penontonnya. Narasi dengan satu narator sudah memakai gaya
              cerita santai: dibuka dengan kail, menyapa &quot;kamu&quot;, kalimat pendek, tahap demi tahap dengan
              masalah lalu solusi. Tulis di sini bila mau lain; aturan ini yang dipakai bila bertentangan.
            </small>
          </label>
          <label className="upload-check">
            <input
              type="checkbox"
              checked={draft.dialogue}
              onChange={(e) => set("dialogue", e.target.checked)}
            />
            <span>
              Percakapan antar tokoh
              <small>
                Narasi ditulis sebagai percakapan beberapa tokoh (bisa dengan narator). Setelah narasi ada
                langkah Aktor untuk membuat atau memilih aktor, suara, dan ilustrasinya.
              </small>
            </span>
          </label>
          <p className="muted style-note">
            Semua video memakai gaya Dunia 3D: kota, tanah, dan benda 3D dengan kamera bergerak, label
            penunjuk, dan teks kuning kata demi kata mengikuti suara.
          </p>
          <label className="field">
            <span>Catatan visual (opsional)</span>
            <textarea
              rows={4}
              value={draft.visual_rules}
              placeholder="Contoh: suasana senja, warna gedung kebiruan, selalu tampilkan sungai."
              onChange={(e) => set("visual_rules", e.target.value)}
            />
            <small>Suasana, warna, dan benda yang kamu mau di adegan 3D.</small>
          </label>
          <label className="field">
            <span>Aturan caption</span>
            <textarea
              rows={3}
              value={draft.caption_rules}
              placeholder="Contoh: sapa penonton dengan &quot;adik-adik&quot;, selalu pakai #BelajarIPA, hindari kata &quot;rahasia&quot;."
              onChange={(e) => set("caption_rules", e.target.value)}
            />
            <small>Gaya judul dan deskripsi untuk memposting video, termasuk hashtag wajib.</small>
          </label>
          <div className="field-row">
            <label className="field">
              <span>Bahasa narasi</span>
              <input value={draft.language} onChange={(e) => set("language", e.target.value)} />
            </label>
            <label className="field">
              <span>Bentuk video</span>
              <select value={draft.aspect} onChange={(e) => set("aspect", e.target.value as Aspect)}>
                {ASPECTS.map((a) => (
                  <option key={a.value} value={a.value}>
                    {a.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <label className="field">
            <span>{draft.dialogue ? "Voice ID Fish Audio untuk narator" : "Voice ID Fish Audio"}</span>
            <input
              value={draft.voice_id}
              placeholder="Kosongkan untuk suara bawaan"
              onChange={(e) => set("voice_id", e.target.value)}
            />
          </label>
          <VoicePicker
            selected={draft.voice_id}
            onPick={(voice) => {
              set("voice_id", voice.id);
              setPickedName(voice.title);
            }}
          />
          {pickedName && draft.voice_id !== saved?.voice_id && (
            <p className="muted" role="status">
              Suara "{pickedName}" dipilih. Klik "Simpan aturan" untuk memakainya.
            </p>
          )}
          <div className="form-actions">
            <button className="btn btn-primary" type="submit" disabled={!dirty || !draft.name.trim()}>
              Simpan aturan
            </button>
            {savedNote && <span className="muted" role="status">Tersimpan</span>}
          </div>
        </form>
      )}
      {saved?.dialogue && <ActorLibrary ws={ws} />}
      </div>

      <aside className="card ws-projects">
      <div className="card-head">Project</div>
      <form
        className="inline-form pad"
        onSubmit={(e) => {
          e.preventDefault();
          void addProject();
        }}
      >
        <label className="sr-only" htmlFor="new-project">
          Nama project
        </label>
        <input
          id="new-project"
          value={name}
          placeholder="Nama project, misalnya Fotosintesis"
          onChange={(e) => setName(e.target.value)}
        />
        <button className="btn btn-primary" type="submit" disabled={!name.trim()}>
          Buat project
        </button>
      </form>

      {projects && projects.length === 0 && (
        <p className="pad muted">Belum ada project. Beri nama di atas, lalu tulis prompt narasinya.</p>
      )}
      {projects && projects.length > 0 && (
        <table className="table table-compact">
          <tbody>
            {projects.map((p) => {
              const status = projectStatus(p, null);
              return (
                <tr key={p.id}>
                  <td className="cell-name">
                    <button
                      className="link"
                      title={p.name}
                      onClick={() => go({ page: "project", ws, project: p.id })}
                    >
                      {p.name}
                    </button>
                    <PipelineDots cells={pipelineCells(p, null)} />
                    <small className="muted">
                      {stepsDone(p)} dari {usedSteps().length} langkah selesai
                    </small>
                  </td>
                  <td className="cell-status">
                    <StatusPill tone={status.tone}>{status.label}</StatusPill>
                  </td>
                  <td className="cell-act">
                    <button className="btn btn-quiet btn-danger-quiet" onClick={() => void removeProject(p)}>
                      Hapus
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      </aside>
      </div>
      {confirmDialog}
    </>
  );
}
