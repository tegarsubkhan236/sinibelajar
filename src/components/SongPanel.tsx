import { convertFileSrc } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useRef, useState } from "react";
import { api, errorText, type ProjectView, type SongView } from "../api";

interface Props {
  ws: string;
  id: string;
  view: ProjectView;
  song: SongView;
  /** Some job is running: uploads and saves wait until it ends. */
  busy: boolean;
  onView: (view: ProjectView) => void;
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("File tidak terbaca"));
    reader.readAsDataURL(file);
  });
}

function secondsText(n: number): string {
  return String(Math.round(n * 10) / 10);
}

/**
 * The song of a kids project: the lyrics and the music style to paste into AI Song Maker, the
 * upload of the song made there, and the second at which each part starts.
 */
export function SongPanel({ ws, id, view, song, busy, onView }: Props) {
  const [copied, setCopied] = useState<string | null>(null);
  const [uploading, setUploading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [starts, setStarts] = useState<string[]>([]);
  const [end, setEnd] = useState("");
  const [saving, setSaving] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  const upload = song.upload;

  useEffect(() => {
    setStarts(upload ? upload.starts.map(secondsText) : []);
    setEnd(upload ? secondsText(upload.end_secs) : "");
  }, [upload]);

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

  const send = async (file: File) => {
    setError(null);
    setUploading(true);
    try {
      onView(await api.uploadSong(ws, id, await readAsDataUrl(file)));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setUploading(false);
    }
  };

  const saveTiming = async () => {
    setError(null);
    const values = starts.map((s) => Number(s.replace(",", ".")));
    const last = Number(end.replace(",", "."));
    if (values.some((v) => Number.isNaN(v)) || Number.isNaN(last)) {
      setError("Isi waktu dengan angka detik, misalnya 12,5.");
      return;
    }
    setSaving(true);
    try {
      onView(await api.saveSongTiming(ws, id, values, last));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setSaving(false);
    }
  };

  const changed =
    upload !== null &&
    (starts.some((s, i) => s !== secondsText(upload.starts[i] ?? 0)) || end !== secondsText(upload.end_secs));

  return (
    <div className="song-panel">
      <p className="muted">
        Buat lagunya di AI Song Maker: salin lirik dan gaya musik di bawah, tempel di alat "Lirik ke Lagu",
        lalu unduh lagunya dan unggah di sini. Video yang dimonetisasi butuh paket berbayar di sana; lagu
        dari paket gratis hanya untuk pemakaian nonkomersial dan harus mencantumkan AI Song Maker.
      </p>
      <p>
        <button
          type="button"
          className="btn btn-quiet"
          onClick={() => void openUrl(song.site).catch((e) => setError(errorText(e)))}
        >
          Buka AI Song Maker
        </button>
      </p>
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
      <div className="picture-prompt">
        <div className="picture-prompt-head">
          <span>Judul: {song.title}</span>
          <button type="button" className="btn btn-quiet" onClick={() => void copy("judul", song.title)}>
            {copied === "judul" ? "Tersalin" : "Salin"}
          </button>
        </div>
      </div>
      <div className="picture-prompt">
        <div className="picture-prompt-head">
          <span>Gaya musik</span>
          <button type="button" className="btn btn-quiet" onClick={() => void copy("gaya", song.style)}>
            {copied === "gaya" ? "Tersalin" : "Salin gaya"}
          </button>
        </div>
        <textarea readOnly rows={2} value={song.style} aria-label="Gaya musik" />
      </div>
      <div className="picture-prompt">
        <div className="picture-prompt-head">
          <span>Lirik</span>
          <button type="button" className="btn btn-quiet" onClick={() => void copy("lirik", song.lyrics)}>
            {copied === "lirik" ? "Tersalin" : "Salin lirik"}
          </button>
        </div>
        <textarea readOnly rows={8} value={song.lyrics} aria-label="Lirik lagu" />
      </div>

      <div className="song-upload">
        <label className={`btn${busy || uploading ? " disabled" : ""}`}>
          {uploading ? "Mengunggah…" : upload ? "Ganti lagu" : "Unggah lagu"}
          <input
            type="file"
            accept="audio/mpeg,audio/mp3,audio/wav,audio/x-wav,audio/mp4,audio/x-m4a,audio/ogg,audio/flac,.mp3,.wav,.m4a,.ogg,.flac"
            hidden
            disabled={busy || uploading}
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) void send(file);
            }}
          />
        </label>
        {upload && (
          <audio
            controls
            preload="metadata"
            src={`${convertFileSrc(`${view.dir}/lagu/${upload.file}`)}?v=${upload.lyrics}-${upload.duration_secs}`}
          />
        )}
      </div>

      {song.outdated && (
        <p className="notice" role="status">
          Lagu ini dibuat dari lirik yang lama. Buat lagu baru dari lirik di atas, lalu unggah lagi.
        </p>
      )}

      {upload && !song.outdated && (
        <div className="song-timing">
          <p className="muted">
            Lagu {secondsText(upload.duration_secs)} detik.{" "}
            {upload.estimated
              ? "Waktu mulai tiap bagian masih perkiraan aplikasi. Dengarkan lagunya, lalu betulkan detiknya agar lirik di layar pas."
              : "Waktu di bawah sudah Anda atur."}{" "}
            Lirik tiap baris muncul berurutan di dalam bagiannya; waktunya tetap kira-kira.
          </p>
          <ol className="song-starts">
            {view.scenes.map((s, i) => (
              <li key={i}>
                <label className="field field-inline">
                  <span>{s.title || `Bagian ${i + 1}`} mulai (detik)</span>
                  <input
                    type="text"
                    inputMode="decimal"
                    value={starts[i] ?? ""}
                    disabled={busy || saving}
                    onChange={(e) => setStarts((all) => all.map((v, k) => (k === i ? e.target.value : v)))}
                  />
                </label>
              </li>
            ))}
            <li>
              <label className="field field-inline">
                <span>Lirik selesai (detik)</span>
                <input
                  type="text"
                  inputMode="decimal"
                  value={end}
                  disabled={busy || saving}
                  onChange={(e) => setEnd(e.target.value)}
                />
              </label>
            </li>
          </ol>
          <button
            type="button"
            className="btn"
            disabled={busy || saving || !changed}
            onClick={() => void saveTiming()}
          >
            {saving ? "Menyimpan…" : "Simpan waktu"}
          </button>
        </div>
      )}
    </div>
  );
}
