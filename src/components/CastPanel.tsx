import { convertFileSrc } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { api, errorText, NARRATOR, type ActorView, type ProjectView, type Scene } from "../api";
import { ActorPictures } from "./ActorPictures";
import { VoicePicker } from "./VoicePicker";

/** Every speaker of the narration except the narrator, in the order they first speak. */
export function speakersOf(scenes: Scene[]): string[] {
  const out: string[] = [];
  for (const s of scenes) {
    for (const l of s.lines ?? []) {
      const name = l.speaker.trim();
      if (name.toLowerCase() === NARRATOR.toLowerCase()) continue;
      if (!out.some((o) => o.toLowerCase() === name.toLowerCase())) out.push(name);
    }
  }
  return out;
}

interface Props {
  ws: string;
  id: string;
  view: ProjectView;
  /** A Lemo film has no voice, so no voice is picked per actor. */
  voiceless: boolean;
  /** Some job is running: changes wait until it ends. */
  busy: boolean;
  /** Bumps when a job ends, so new drawings show up. */
  tick: number;
  onView: (v: ProjectView) => void;
}

/**
 * The actor step's content: each speaker of the conversation with the actor that plays them.
 * The user can pick another actor from the workspace, give an actor a voice and ask for a new
 * drawing. The step itself (the button on the card) makes the missing actors and drawings.
 */
export function CastPanel({ ws, id, view, voiceless, busy, tick, onView }: Props) {
  const [actors, setActors] = useState<ActorView[]>([]);
  const [voiceFor, setVoiceFor] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    api.listActors(ws).then(setActors, (e) => setError(errorText(e)));
  }, [ws]);

  useEffect(() => {
    load();
  }, [load, tick]);

  const speakers = speakersOf(view.scenes);
  if (speakers.length === 0) {
    return (
      <p className="muted">
        Narasi ini dibacakan satu narator, jadi tidak ada aktor. Nyalakan "Percakapan antar tokoh" di
        aturan workspace untuk naskah dengan aktor.
      </p>
    );
  }

  const roleOf = (speaker: string) =>
    view.cast.roles.find((r) => r.speaker.toLowerCase() === speaker.toLowerCase())?.actor_id ?? "";

  async function act(work: () => Promise<void>) {
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <div className="cast">
      {view.cast.notes.length > 0 && (
        <ul className="notice cast-notes">
          {view.cast.notes.map((n) => (
            <li key={n}>{n}</li>
          ))}
        </ul>
      )}
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
      <ul className="cast-list" aria-label="Aktor per tokoh">
        {speakers.map((speaker) => {
          const actorId = roleOf(speaker);
          const entry = actors.find((a) => a.actor.id === actorId);
          return (
            <li key={speaker} className="cast-row">
              <div className="cast-still">
                {entry?.still ? (
                  <img
                    src={`${convertFileSrc(entry.still)}?v=${entry.still_version ?? 0}`}
                    alt={`Ilustrasi ${entry.actor.name}`}
                  />
                ) : (
                  <span className="muted">Belum ada gambar</span>
                )}
              </div>
              <div className="cast-info">
                <strong>{speaker}</strong>
                <label className="field">
                  <span>Diperankan oleh</span>
                  <select
                    value={actorId}
                    disabled={busy}
                    onChange={(e) =>
                      void act(async () => onView(await api.setCastRole(ws, id, speaker, e.target.value)))
                    }
                  >
                    {!actorId && <option value="">Belum dipilih (dibuat saat langkah dijalankan)</option>}
                    {actors.map((a) => (
                      <option key={a.actor.id} value={a.actor.id}>
                        {a.actor.name}
                      </option>
                    ))}
                  </select>
                </label>
                {entry && (
                  <>
                    <p className="muted">{entry.actor.appearance}</p>
                    {!voiceless && (
                      <p>
                        Suara: {entry.actor.voice_title || (entry.actor.voice_id ? entry.actor.voice_id : "belum dipilih")}
                      </p>
                    )}
                    <div className="form-actions">
                      {!voiceless && (
                        <button
                          type="button"
                          className="btn"
                          disabled={busy}
                          onClick={() => setVoiceFor(voiceFor === entry.actor.id ? null : entry.actor.id)}
                        >
                          {voiceFor === entry.actor.id ? "Tutup daftar suara" : "Pilih suara"}
                        </button>
                      )}
                      <button
                        type="button"
                        className="btn btn-quiet"
                        disabled={busy || !entry.still}
                        title="Gambar dibuat ulang saat langkah Aktor dijalankan lagi"
                        onClick={() =>
                          void act(async () => {
                            setActors(await api.redrawActor(ws, entry.actor.id, id));
                            onView(await api.getProject(ws, id));
                          })
                        }
                      >
                        Gambar ulang
                      </button>
                    </div>
                    <ActorPictures
                      ws={ws}
                      entry={entry}
                      busy={busy}
                      onActors={setActors}
                      onUploaded={() => void act(async () => onView(await api.getProject(ws, id)))}
                    />
                    {voiceFor === entry.actor.id && (
                      <VoicePicker
                        selected={entry.actor.voice_id}
                        lead={`Suara untuk ${entry.actor.name}. Tiap aktor sebaiknya punya suara yang berbeda.`}
                        onPick={(voice) =>
                          void act(async () => {
                            const next = { ...entry.actor, voice_id: voice.id, voice_title: voice.title };
                            setActors(await api.saveActor(ws, next, id));
                            setVoiceFor(null);
                            onView(await api.getProject(ws, id));
                          })
                        }
                      />
                    )}
                  </>
                )}
              </div>
            </li>
          );
        })}
      </ul>
      {!voiceless && (
        <p className="muted">Baris "{NARRATOR}" dibacakan dengan suara workspace.</p>
      )}
    </div>
  );
}

