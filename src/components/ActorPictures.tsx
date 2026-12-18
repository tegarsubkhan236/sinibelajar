import { convertFileSrc } from "@tauri-apps/api/core";
import { useRef, useState } from "react";
import { api, errorText, type ActorView } from "../api";

interface Props {
  ws: string;
  entry: ActorView;
  /** Some job is running: uploads wait until it ends. */
  busy: boolean;
  /** The actor list after an upload. */
  onActors: (actors: ActorView[]) => void;
  /** Called after an upload, so a project can show its steps as needing a new run. */
  onUploaded?: () => void;
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("File tidak terbaca"));
    reader.readAsDataURL(file);
  });
}

/**
 * Pictures the user makes for an actor on another website: a ready-made prompt for each
 * picture with a copy button, and an upload button that puts the result in the right place.
 */
export function ActorPictures({ ws, entry, busy, onActors, onUploaded }: Props) {
  const [open, setOpen] = useState(entry.uploaded);
  const [copied, setCopied] = useState<string | null>(null);
  const [uploading, setUploading] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const name = entry.actor.name;

  const copy = async (key: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(key);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setCopied(null), 1800);
    } catch {
      setError("Tidak bisa menyalin ke clipboard.");
    }
  };

  const upload = async (slot: string, file: File) => {
    setError(null);
    setUploading(slot);
    try {
      const data = await readAsDataUrl(file);
      onActors(await api.uploadActorPicture(ws, entry.actor.id, slot, data));
      onUploaded?.();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setUploading(null);
    }
  };

  if (!open) {
    return (
      <button type="button" className="btn" onClick={() => setOpen(true)}>
        Buat gambar sendiri
      </button>
    );
  }

  return (
    <div className="actor-pictures">
      <div className="actor-pictures-head">
        <strong>Gambar {name} buatan sendiri</strong>
        <button type="button" className="btn btn-quiet" onClick={() => setOpen(false)}>
          Tutup
        </button>
      </div>
      <p className="muted">
        Salin prompt, buat gambarnya di situs gambar gratis seperti Leonardo, lalu unggah hasilnya di
        sini. Ekspresi memakai latar hijau polos yang dipotong otomatis; latar polos lain atau transparan
        juga bisa. Gambar mulut terbuka tidak wajib: tanpa itu, mulut {name} tidak bergerak saat bicara di
        ekspresi tersebut. Bila hasilnya meleset, terjemahkan bagian "Appearance" ke bahasa Inggris.
      </p>
      {entry.uploaded && (
        <p className="muted">"Gambar ulang" menghapus semua gambar unggahan {name}.</p>
      )}
      {entry.picture_notes.length > 0 && (
        <ul className="notice cast-notes">
          {entry.picture_notes.map((n) => (
            <li key={n}>{n}</li>
          ))}
        </ul>
      )}
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
      <div className="picture-prompt">
        <div className="picture-prompt-head">
          <span>Prompt negatif (untuk semua gambar)</span>
          <button type="button" className="btn btn-quiet" onClick={() => void copy("negatif", entry.negative_prompt)}>
            {copied === "negatif" ? "Tersalin" : "Salin"}
          </button>
        </div>
        <textarea readOnly rows={2} value={entry.negative_prompt} aria-label="Prompt negatif" />
      </div>
      <ul className="picture-slots" aria-label={`Gambar ${name}`}>
        {entry.pictures.map((p) => (
          <li key={p.slot} className="picture-slot">
            <div className="cast-still picture-thumb">
              {p.path ? (
                <img src={`${convertFileSrc(p.path)}?v=${p.version ?? 0}`} alt={`${name}: ${p.label}`} />
              ) : (
                <span className="muted">Belum ada</span>
              )}
            </div>
            <div className="picture-prompt">
              <div className="picture-prompt-head">
                <span>
                  {p.label}
                  {p.optional && <span className="muted"> (tidak wajib)</span>}
                </span>
                <span className="form-actions">
                  <button type="button" className="btn btn-quiet" onClick={() => void copy(p.slot, p.prompt)}>
                    {copied === p.slot ? "Tersalin" : "Salin prompt"}
                  </button>
                  <label className={`btn${busy || uploading ? " disabled" : ""}`}>
                    {uploading === p.slot ? "Mengunggah…" : p.path ? "Ganti gambar" : "Unggah"}
                    <input
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      hidden
                      disabled={busy || uploading !== null}
                      onChange={(e) => {
                        const file = e.target.files?.[0];
                        e.target.value = "";
                        if (file) void upload(p.slot, file);
                      }}
                    />
                  </label>
                </span>
              </div>
              <textarea readOnly rows={3} value={p.prompt} aria-label={`Prompt ${p.label}`} />
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
