import { useCallback, useEffect, useState } from "react";
import { api, errorText, STEPS, type Aspect, type Project, type Workspace } from "../api";
import type { Go } from "../App";
import { StylePicker } from "../components/StylePicker";
import { VoicePicker } from "../components/VoicePicker";

const ASPECTS: { value: Aspect; label: string }[] = [
  { value: "16:9", label: "16:9, layar lebar (1280x720)" },
  { value: "9:16", label: "9:16, vertikal (720x1280)" },
  { value: "1:1", label: "1:1, persegi (720x720)" },
];

function doneCount(p: Project): number {
  return STEPS.filter((s) => p.steps[s].status === "done").length;
}

export function WorkspacePage({ ws, go }: { ws: string; go: Go }) {
  const [saved, setSaved] = useState<Workspace | null>(null);
  const [draft, setDraft] = useState<Workspace | null>(null);
  const [projects, setProjects] = useState<Project[] | null>(null);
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

  function set<K extends keyof Workspace>(key: K, value: Workspace[K]) {
    setDraft((d) => (d ? { ...d, [key]: value } : d));
  }

  return (
    <>
      <nav className="crumbs" aria-label="Lokasi">
        <button className="crumb" onClick={() => go({ page: "library" })}>
          Semua workspace
        </button>
      </nav>
      <h1>{saved?.name ?? "Workspace"}</h1>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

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
          <StylePicker selected={draft.animation_style} onPick={(id) => set("animation_style", id)} />
          <p className="muted style-note">
            Berlaku untuk video yang dibuat atau dibuat ulang setelah ini; video yang sudah ada tidak berubah.
          </p>
          <label className="field">
            <span>
              {draft.animation_style === "custom" ? "Aturan visual" : "Catatan visual tambahan (opsional)"}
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
            <span>Voice ID Fish Audio</span>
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

      <h2 className="section-title">Project</h2>
      <form
        className="inline-form"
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
        <p className="empty">Belum ada project. Beri nama di atas, lalu tulis prompt narasinya.</p>
      )}
      <ul className="rows">
        {projects?.map((p) => (
          <li key={p.id} className="row">
            <button className="row-main" onClick={() => go({ page: "project", ws, project: p.id })}>
              <span className="row-title">{p.name}</span>
              <span className="row-meta">{doneCount(p)} dari 4 langkah selesai</span>
            </button>
            <button className="btn btn-quiet" onClick={() => void removeProject(p)}>
              Hapus
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
