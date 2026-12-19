import { useState } from "react";
import { errorText, type Project } from "../api";

interface Props {
  project: Project;
  busy: boolean;
  onChange: (forKids: boolean) => Promise<void>;
}

/** The per-project "made for kids" mark: only the upload uses it, no step has to run again. */
export function KidsSwitch({ project, busy, onChange }: Props) {
  const [error, setError] = useState<string | null>(null);

  return (
    <div className="kids">
      <label className="upload-check">
        <input
          type="checkbox"
          checked={project.for_kids}
          disabled={busy}
          title={busy ? "Tunggu proses yang berjalan selesai" : undefined}
          onChange={(e) => {
            setError(null);
            void onChange(e.target.checked).catch((err) => setError(errorText(err)));
          }}
        />
        <span>
          Untuk anak (YouTube Kids)
          <small>
            Video ditandai "dibuat untuk anak" saat diunggah. Isi video tidak berubah dan tidak ada langkah yang
            perlu dibuat ulang. YouTube lalu mematikan komentar, lonceng notifikasi, kartu dan layar akhir, iklan
            yang dipersonalisasi, serta simpan ke playlist.
          </small>
        </span>
      </label>
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
