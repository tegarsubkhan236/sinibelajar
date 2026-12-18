import { useCallback, useEffect, useState } from "react";
import {
  api,
  errorText,
  type Aspect,
  type LemoStatus,
  type Project,
  type Workspace,
} from "../api";
import type { Go } from "../App";
import { ActorLibrary } from "../components/ActorLibrary";
import { LemoPicker } from "../components/LemoPicker";
import { StylePicker } from "../components/StylePicker";
import { PipelineDots, StatusPill } from "../components/ui";
import { pipelineCells, projectStatus, stepsDone, usedSteps } from "../lib/pipeline";
import { VoicePicker } from "../components/VoicePicker";

const ASPECTS: { value: Aspect; label: string }[] = [
  { value: "16:9", label: "16:9, layar lebar (1280x720)" },
  { value: "9:16", label: "9:16, vertikal (720x1280)" },
  { value: "1:1", label: "1:1, persegi (720x720)" },
];

/**
 * The visual rules every workspace was created with before animation styles existed. Under a preset
 * style this text ("flat, light background, no decoration") contradicts the style, so it is cleared
 * when a preset is picked; anything the user edited stays.
 */
const OLD_DEFAULT_VISUAL_RULES =
  "Gaya datar dan bersih, latar terang, warna solid, teks besar yang mudah dibaca, " +
  "diagram sederhana tanpa banyak hiasan.";

export function WorkspacePage({ ws, go, onSaved }: { ws: string; go: Go; onSaved: () => void }) {
  const [saved, setSaved] = useState<Workspace | null>(null);
  const [draft, setDraft] = useState<Workspace | null>(null);
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [savedNote, setSavedNote] = useState(false);
  const [pickedName, setPickedName] = useState<string | null>(null);
  const [styleIds, setStyleIds] = useState<string[] | null>(null);
  const [lemo, setLemo] = useState<LemoStatus | null>(null);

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
  useEffect(() => {
    api
      .listStyles()
      .then((list) => setStyleIds(list.map((s) => s.id)))
      .catch(() => setStyleIds([]));
  }, []);

  useEffect(() => {
    api.getLemoStatus().then(setLemo, () => setLemo(null));
  }, []);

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
    if (!window.confirm(`Hapus project "${p.name}" beserta semua hasilnya?`)) return;
    try {
      await api.deleteProject(ws, p.id);
      await load();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function removeWorkspace() {
    const label = saved?.name ?? "ini";
    if (!window.confirm(`Hapus workspace "${label}" beserta semua project di dalamnya?`)) return;
    try {
      await api.deleteWorkspace(ws);
      go({ page: "library" });
    } catch (e) {
      setError(errorText(e));
    }
  }

  function pickStyle(id: string) {
    setDraft((d) => {
      if (!d) return d;
      const clear = id !== "custom" && d.visual_rules.trim() === OLD_DEFAULT_VISUAL_RULES;
      return { ...d, animation_style: id, visual_rules: clear ? "" : d.visual_rules };
    });
  }

  function set<K extends keyof Workspace>(key: K, value: Workspace[K]) {
    setDraft((d) => (d ? { ...d, [key]: value } : d));
  }

  return (
    <>
      <div className="page-head">
        <h1>{saved?.name ?? "Workspace"}</h1>
        <button className="btn btn-quiet" onClick={() => void removeWorkspace()}>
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
            <small>Gaya bahasa, panjang video, dan siapa penontonnya.</small>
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
          <fieldset className="engine">
            <legend>Mesin video</legend>
            <label className="upload-check">
              <input
                type="radio"
                name="video-engine"
                checked={draft.video_engine !== "lemo"}
                onChange={() => set("video_engine", "remotion")}
              />
              <span>
                Cepat (Remotion)
                <small>Animasi dari kode SVG dan CSS. Murah dan cepat, tetapi gerakannya lebih kaku.</small>
              </span>
            </label>
            <label className="upload-check">
              <input
                type="radio"
                name="video-engine"
                checked={draft.video_engine === "lemo"}
                onChange={() => set("video_engine", "lemo")}
              />
              <span>
                Sinematik (Lemo)
                <small>Animasi sungguhan (canvas, WebGL) dengan gaya film. Lambat dan mahal.</small>
              </span>
            </label>
          </fieldset>
          {draft.video_engine === "lemo" ? (
            <>
              {lemo && !lemo.ready && (
                <p className="notice" role="status">
                  Lemo belum siap. Buka Pengaturan (di bagian atas) untuk memasangnya dan memberi izin.
                </p>
              )}
              <LemoPicker selected={draft.lemo_style} onPick={(slug) => set("lemo_style", slug)} />
            </>
          ) : (
            <>
              <StylePicker selected={draft.animation_style} onPick={pickStyle} />
              <p className="muted style-note">
                Berlaku untuk video yang dibuat atau dibuat ulang setelah ini; video yang sudah ada tidak
                berubah.
              </p>
            </>
          )}
          <label className="field">
            <span>
              {draft.video_engine === "lemo"
                ? "Catatan arahan visual (opsional)"
                : styleIds !== null && styleIds.includes(draft.animation_style)
                  ? "Catatan visual tambahan (opsional)"
                  : "Aturan visual"}
            </span>
            <textarea
              rows={4}
              value={draft.visual_rules}
              onChange={(e) => set("visual_rules", e.target.value)}
            />
            <small>Warna, gaya gambar, dan ukuran teks pada animasi.</small>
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
              const voiceless = saved?.video_engine === "lemo";
              const status = projectStatus(p, null, voiceless);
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
                    <PipelineDots cells={pipelineCells(p, null, voiceless)} />
                    <small className="muted">
                      {stepsDone(p, voiceless)} dari {usedSteps(voiceless).length} langkah selesai
                    </small>
                  </td>
                  <td className="cell-status">
                    <StatusPill tone={status.tone}>{status.label}</StatusPill>
                  </td>
                  <td className="cell-act">
                    <button className="btn btn-quiet" onClick={() => void removeProject(p)}>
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
    </>
  );
}
