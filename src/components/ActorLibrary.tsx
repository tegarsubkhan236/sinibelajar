import { convertFileSrc } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { api, errorText, type Actor, type ActorView } from "../api";
import { ActorPictures } from "./ActorPictures";
import { VoicePicker } from "./VoicePicker";

const EMPTY: Actor = { id: "", name: "", appearance: "", personality: "", voice_id: "", voice_title: "" };

/**
 * The workspace's actors: added by hand here or made by a project's actor step. Each one keeps
 * its looks, voice and drawing for every project of the workspace.
 */
export function ActorLibrary({ ws }: { ws: string }) {
  const [actors, setActors] = useState<ActorView[] | null>(null);
  const [draft, setDraft] = useState<Actor | null>(null);
  const [voiceFor, setVoiceFor] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    api.listActors(ws).then(setActors, (e) => setError(errorText(e)));
  }, [ws]);
  useEffect(() => {
    load();
  }, [load]);

  async function act(work: () => Promise<ActorView[]>) {
    setError(null);
    try {
      setActors(await work());
      return true;
    } catch (e) {
      setError(errorText(e));
      return false;
    }
  }

  return (
    <section className="actors" aria-label="Aktor">
      <h2>Aktor</h2>
      <p className="lead">
        Tokoh percakapan di workspace ini. Langkah Aktor di tiap project memakai aktor yang namanya cocok
        dan membuat yang belum ada, lengkap dengan ilustrasinya.
      </p>
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
      {actors && actors.length === 0 && <p className="muted">Belum ada aktor.</p>}
      <ul className="cast-list">
        {(actors ?? []).map((a) => (
          <li key={a.actor.id} className="cast-row">
            <div className="cast-still">
              {a.still ? (
                <img src={`${convertFileSrc(a.still)}?v=${a.still_version ?? 0}`} alt={`Ilustrasi ${a.actor.name}`} />
              ) : (
                <span className="muted">Belum ada gambar</span>
              )}
            </div>
            <div className="cast-info">
              <strong>{a.actor.name}</strong>
              <p className="muted">{a.actor.appearance}</p>
              <p>Suara: {a.actor.voice_title || a.actor.voice_id || "belum dipilih"}</p>
              <div className="form-actions">
                <button type="button" className="btn" onClick={() => setDraft(a.actor)}>
                  Ubah
                </button>
                <button
                  type="button"
                  className="btn"
                  onClick={() => setVoiceFor(voiceFor === a.actor.id ? null : a.actor.id)}
                >
                  {voiceFor === a.actor.id ? "Tutup daftar suara" : "Pilih suara"}
                </button>
                <button
                  type="button"
                  className="btn btn-quiet"
                  onClick={() => {
                    if (window.confirm(`Hapus aktor "${a.actor.name}" beserta ilustrasinya?`)) {
                      void act(() => api.deleteActor(ws, a.actor.id));
                    }
                  }}
                >
                  Hapus
                </button>
              </div>
              <ActorPictures ws={ws} entry={a} busy={false} onActors={setActors} />
              {voiceFor === a.actor.id && (
                <VoicePicker
                  selected={a.actor.voice_id}
                  lead={`Suara untuk ${a.actor.name}.`}
                  onPick={(voice) =>
                    void act(() => api.saveActor(ws, { ...a.actor, voice_id: voice.id, voice_title: voice.title })).then(
                      (ok) => ok && setVoiceFor(null),
                    )
                  }
                />
              )}
            </div>
          </li>
        ))}
      </ul>

      {draft ? (
        <form
          className="rules"
          onSubmit={(e) => {
            e.preventDefault();
            void act(() => api.saveActor(ws, draft)).then((ok) => ok && setDraft(null));
          }}
        >
          <label className="field">
            <span>Nama</span>
            <input value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
          </label>
          <label className="field">
            <span>Penampilan</span>
            <textarea
              rows={2}
              value={draft.appearance}
              placeholder="Contoh: remaja, rambut ikal hitam, kacamata bulat, jaket hijau."
              onChange={(e) => setDraft({ ...draft, appearance: e.target.value })}
            />
            <small>Dipakai untuk menggambar ilustrasinya. Mengubahnya membuat gambar baru.</small>
          </label>
          <label className="field">
            <span>Kepribadian</span>
            <input
              value={draft.personality}
              onChange={(e) => setDraft({ ...draft, personality: e.target.value })}
            />
          </label>
          <div className="form-actions">
            <button className="btn btn-primary" type="submit" disabled={!draft.name.trim()}>
              Simpan aktor
            </button>
            <button className="btn" type="button" onClick={() => setDraft(null)}>
              Batal
            </button>
          </div>
        </form>
      ) : (
        <button type="button" className="btn" onClick={() => setDraft(EMPTY)}>
          Tambah aktor
        </button>
      )}
    </section>
  );
}
