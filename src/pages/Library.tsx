import { useCallback, useEffect, useState } from "react";
import { api, errorText, type Workspace } from "../api";
import type { Go } from "../App";

const DEFAULT_NARRATION_RULES =
  "Tulis narasi dalam bahasa Indonesia yang santai dan mudah dipahami pelajar SMP. " +
  "Satu ide per adegan, kalimat pendek, istilah sulit langsung dijelaskan. " +
  "Total sekitar dua menit.";

export function Library({ go }: { go: Go }) {
  const [items, setItems] = useState<Workspace[] | null>(null);
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    api.listWorkspaces().then(setItems, (e) => setError(errorText(e)));
  }, []);
  useEffect(load, [load]);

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
        // Default style for new workspaces; must be an id in the catalogue (src-tauri/src/styles.rs).
        animation_style: "notebook",
        video_engine: "remotion",
        lemo_style: "",
      });
      setName("");
      go({ page: "workspace", ws: ws.id });
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function remove(w: Workspace) {
    if (!window.confirm(`Hapus workspace "${w.name}" beserta semua project di dalamnya?`)) return;
    try {
      await api.deleteWorkspace(w.id);
      load();
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <>
      <h1>Workspace</h1>
      <p className="lead">
        Satu workspace menyimpan aturan prompt yang dipakai semua project di dalamnya.
      </p>

      <form
        className="inline-form"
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
          value={name}
          placeholder="Nama workspace, misalnya IPA SMP"
          onChange={(e) => setName(e.target.value)}
        />
        <button className="btn btn-primary" type="submit" disabled={!name.trim()}>
          Buat workspace
        </button>
      </form>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      {items && items.length === 0 && (
        <p className="empty">Belum ada workspace. Beri nama di atas, lalu atur aturan prompt-nya.</p>
      )}
      <ul className="rows">
        {items?.map((w) => (
          <li key={w.id} className="row">
            <button className="row-main" onClick={() => go({ page: "workspace", ws: w.id })}>
              <span className="row-title">{w.name}</span>
              <span className="row-meta">
                Bahasa {w.language}, video {w.aspect}
              </span>
            </button>
            <button className="btn btn-quiet" onClick={() => void remove(w)}>
              Hapus
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
