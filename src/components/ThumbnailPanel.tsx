import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { api, errorText, type ProjectView, type ThumbnailSource } from "../api";

interface Props {
  ws: string;
  id: string;
  view: ProjectView;
  /** Some job is running: changes wait until it ends. */
  busy: boolean;
  onView: (view: ProjectView) => void;
}

const SOURCE: Record<ThumbnailSource, string> = {
  sendiri: "Gambar unggahan Anda",
  adegan: "Adegan 3D buatan Claude",
  templat: "Templat judul (cadangan)",
  bingkai: "Potongan video",
};

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("File tidak terbaca"));
    reader.readAsDataURL(file);
  });
}

/**
 * The project's thumbnail: the picture, its big text (editable, redrawn without Claude), a new
 * 3D design on request, and the user's own picture, which wins over the app's until removed.
 */
export function ThumbnailPanel({ ws, id, view, busy, onView }: Props) {
  const t = view.thumbnail;
  const [teks, setTeks] = useState(t.teks);
  const [sorot, setSorot] = useState(t.sorot ?? "");
  const [doing, setDoing] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setTeks(t.teks);
    setSorot(t.sorot ?? "");
  }, [t.teks, t.sorot]);

  const act = async (name: string, work: () => Promise<ProjectView>) => {
    setDoing(name);
    setError(null);
    try {
      onView(await work());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setDoing(null);
    }
  };

  const off = busy || doing !== null;
  const changed = teks.trim() !== t.teks || sorot.trim() !== (t.sorot ?? "");
  const tall = t.tinggi > t.lebar;

  return (
    <section className="thumb-panel" aria-label="Thumbnail">
      <h3>Thumbnail</h3>
      {view.thumbnail_version !== null ? (
        <img
          className={`thumb-picture${tall ? " thumb-tall" : ""}`}
          src={`${convertFileSrc(`${view.dir}/thumbnail.jpg`)}?v=${view.thumbnail_version}`}
          alt="Thumbnail video"
        />
      ) : (
        <div className="player player-empty">Thumbnail dibuat setelah langkah video</div>
      )}
      <p className="muted thumb-meta">
        {t.sumber ? SOURCE[t.sumber] : "Belum ada"} · {t.lebar}×{t.tinggi}
      </p>
      {t.catatan && !t.sendiri && <p className="notice">{t.catatan}</p>}
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      {t.sendiri ? (
        <p className="muted">
          Gambar unggahan Anda dipakai dan tidak pernah ditimpa aplikasi. Hapus unggahan untuk memakai
          thumbnail 3D lagi.
        </p>
      ) : (
        t.ada_adegan && (
          <form
            className="thumb-text"
            onSubmit={(e) => {
              e.preventDefault();
              void act("teks", () => api.setThumbnailText(ws, id, teks, sorot.trim() || null));
            }}
          >
            <label className="field">
              <span>Teks besar</span>
              <input value={teks} maxLength={40} disabled={off} onChange={(e) => setTeks(e.target.value)} />
            </label>
            <label className="field">
              <span>Kata kuning</span>
              <input value={sorot} disabled={off} onChange={(e) => setSorot(e.target.value)} />
            </label>
            <button type="submit" className="btn" disabled={off || !changed || !teks.trim()}>
              {doing === "teks" ? "Menggambar…" : "Simpan teks"}
            </button>
          </form>
        )
      )}

      <div className="form-actions thumb-actions">
        {!t.sendiri && view.scenes.length > 0 && (
          <button
            type="button"
            className="btn"
            disabled={off}
            title="Satu panggilan singkat ke Claude"
            onClick={() => void act("ulang", () => api.redesignThumbnail(ws, id))}
          >
            {doing === "ulang" ? "Merancang…" : t.ada_adegan ? "Buat ulang gambar 3D" : "Buat gambar 3D"}
          </button>
        )}
        <label className={`btn${off ? " disabled" : ""}`}>
          {doing === "unggah" ? "Mengunggah…" : t.sendiri ? "Ganti unggahan" : "Unggah thumbnail sendiri"}
          <input
            type="file"
            accept="image/png,image/jpeg,image/webp"
            hidden
            disabled={off}
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file)
                void act("unggah", async () => api.uploadThumbnail(ws, id, await readAsDataUrl(file)));
            }}
          />
        </label>
        {t.sendiri && (
          <button
            type="button"
            className="btn btn-quiet"
            disabled={off}
            onClick={() => void act("hapus", () => api.removeOwnThumbnail(ws, id))}
          >
            Hapus unggahan
          </button>
        )}
      </div>
      {!t.sendiri && (
        <p className="muted">
          Gambar sendiri dipotong ke {t.lebar}×{t.tinggi}
          {tall ? " (tegak, untuk Shorts)" : ""}.
        </p>
      )}
    </section>
  );
}
