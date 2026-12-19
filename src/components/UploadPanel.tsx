import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import { errorText, type Privacy, type Project, type Uploaded, type UploadOptions } from "../api";
import { KidsSwitch } from "./KidsSwitch";

type Mode = Privacy | "schedule";

const MODES: { id: Mode; label: string; hint: string }[] = [
  { id: "private", label: "Pribadi", hint: "Hanya kamu yang bisa melihat." },
  { id: "unlisted", label: "Tidak publik", hint: "Siapa pun dengan tautan bisa menonton." },
  { id: "public", label: "Publik", hint: "Langsung tampil di channel." },
  { id: "schedule", label: "Jadwalkan", hint: "Pribadi dulu, lalu publik pada waktu yang dipilih." },
];

/** Value for <input type="datetime-local"> (local time) from a UTC ISO string. */
function toLocalInput(utc: string | null): string {
  if (!utc) return "";
  const d = new Date(utc);
  if (Number.isNaN(d.getTime())) return "";
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** UTC ISO string without milliseconds, from a datetime-local value. */
function toUtc(local: string): string | null {
  const d = new Date(local);
  if (!local || Number.isNaN(d.getTime())) return null;
  return d.toISOString().replace(/\.\d{3}Z$/, "Z");
}

interface Props {
  project: Project;
  busy: boolean;
  /** Saves the project's "made for kids" choice. */
  onAudience: (forKids: boolean) => Promise<void>;
  options: UploadOptions;
  uploaded: Uploaded | null;
  /** The next upload updates `uploaded` instead of adding a video. */
  updates: boolean;
  onSave: (options: UploadOptions) => Promise<void>;
  /** Copies video and caption into the export folder; returns the video path. */
  onExport: () => Promise<string>;
}

export function UploadPanel({ project, busy, onAudience, options, uploaded, updates, onSave, onExport }: Props) {
  const [mode, setMode] = useState<Mode>(options.publish_at ? "schedule" : options.privacy);
  const [when, setWhen] = useState(toLocalInput(options.publish_at));
  const [synthetic, setSynthetic] = useState(options.synthetic);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setMode(options.publish_at ? "schedule" : options.privacy);
    setWhen(toLocalInput(options.publish_at));
    setSynthetic(options.synthetic);
  }, [options]);

  async function save(nextMode: Mode, nextWhen: string, nextSynthetic: boolean) {
    setMode(nextMode);
    setWhen(nextWhen);
    setSynthetic(nextSynthetic);
    setError(null);
    const schedule = nextMode === "schedule";
    try {
      await onSave({
        privacy: schedule ? "private" : nextMode,
        publish_at: schedule ? toUtc(nextWhen) : null,
        synthetic: nextSynthetic,
      });
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <div className="upload">
      <KidsSwitch project={project} busy={busy} onChange={onAudience} />
      {uploaded && updates && uploaded.made_for_kids !== project.for_kids && (
        <p className="notice" role="status">
          Video ini di YouTube tercatat {uploaded.made_for_kids ? "untuk anak" : "bukan untuk anak"}. Pembaruan
          berikutnya mengubahnya menjadi {project.for_kids ? "untuk anak" : "bukan untuk anak"}.
        </p>
      )}

      <fieldset className="upload-modes">
        <legend>Siapa yang bisa menonton</legend>
        {MODES.map((m) => (
          <label key={m.id} className="upload-mode">
            <input
              type="radio"
              name="privacy"
              checked={mode === m.id}
              onChange={() => void save(m.id, when, synthetic)}
            />
            <span>
              {m.label}
              <small>{m.hint}</small>
            </span>
          </label>
        ))}
      </fieldset>

      {mode === "schedule" && (
        <label className="field">
          <span>Tayang pada (waktu setempat)</span>
          <input
            type="datetime-local"
            value={when}
            onChange={(e) => void save(mode, e.target.value, synthetic)}
          />
        </label>
      )}

      <label className="upload-check">
        <input
          type="checkbox"
          checked={synthetic}
          onChange={(e) => void save(mode, when, e.target.checked)}
        />
        <span>
          Tandai sebagai konten buatan AI
          <small>Suara dan animasi dibuat oleh AI. YouTube meminta hal ini diungkapkan.</small>
        </span>
      </label>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      {uploaded && (
        <div className="notice">
          <p>
            Terunggah: <strong>{uploaded.title}</strong>
            {uploaded.publish_at ? " (dijadwalkan)" : ` (${uploaded.privacy})`}
            {uploaded.made_for_kids && ", untuk anak"}
          </p>
          <div className="caption-actions">
            <button
              type="button"
              className="btn btn-quiet"
              onClick={() => void openUrl(uploaded.url).catch((e) => setError(errorText(e)))}
            >
              Buka di YouTube
            </button>
            <button
              type="button"
              className="btn btn-quiet"
              onClick={() =>
                void openUrl(`https://studio.youtube.com/video/${uploaded.video_id}/edit`).catch((e) =>
                  setError(errorText(e)),
                )
              }
            >
              Buka di Studio
            </button>
          </div>
        </div>
      )}
      <div className="caption-actions">
        <button
          type="button"
          className="btn btn-quiet"
          onClick={() =>
            void onExport()
              .then((path) => revealItemInDir(path))
              .catch((e) => setError(errorText(e)))
          }
        >
          Ekspor paket posting
        </button>
        <small className="muted">Video dan caption.txt di satu folder, untuk diposting manual atau ke aplikasi lain.</small>
      </div>
      {uploaded?.thumbnail_note && (
        <p className="notice" role="status">
          Video terunggah, tetapi thumbnail belum terpasang: {uploaded.thumbnail_note}
        </p>
      )}
      <p className="hint">
        Memakai caption gaya yang sedang dipilih. Proyek API Google yang belum diaudit bisa dipaksa
        YouTube menjadi Pribadi.{" "}
        {uploaded &&
          (updates
            ? "Video ini sudah ada di YouTube: tombol di atas hanya memperbarui judul, deskripsi, pengaturan, dan thumbnail, tanpa video baru."
            : "Video dibuat ulang sejak diunggah. YouTube tidak bisa mengganti isi video, jadi unggahan berikutnya menjadi video baru.")}
      </p>
    </div>
  );
}
