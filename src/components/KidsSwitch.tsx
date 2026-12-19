import { useState } from "react";
import { errorText, type Project } from "../api";

interface Props {
  project: Project;
  busy: boolean;
  onChange: (forKids: boolean) => Promise<void>;
}

function audience(forKids: boolean): string {
  return forKids ? "anak" : "penonton umum";
}

/** The per-project "made for kids" choice, with what YouTube turns off and what is out of date. */
export function KidsSwitch({ project, busy, onChange }: Props) {
  const [error, setError] = useState<string | null>(null);
  const kids = project.for_kids;
  const narrationOff = project.narration_for_kids !== null && project.narration_for_kids !== kids;
  const captionOff = project.caption_for_kids !== null && project.caption_for_kids !== kids;

  return (
    <div className="kids">
      <label className="upload-check">
        <input
          type="checkbox"
          checked={kids}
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
            Video anak berupa lagu: Claude menulis lirik lagu baru, Anda membuat lagunya di AI Song Maker lalu
            mengunggahnya, tanpa narasi dan tanpa suara Fish Audio. Adegan, caption, dan thumbnail mengikuti
            aturan konten anak, lalu video diunggah sebagai "dibuat untuk anak". YouTube lalu mematikan
            komentar, lonceng notifikasi, kartu dan layar akhir, iklan yang dipersonalisasi, serta simpan ke
            playlist. Channel tetap satu.
          </small>
        </span>
      </label>
      {(narrationOff || captionOff) && (
        <p className="notice" role="status">
          {narrationOff &&
            (kids
              ? "Yang ada sekarang narasi untuk penonton umum, bukan lirik lagu. Jalankan ulang langkah pertama untuk menulis lirik lagu. "
              : "Yang ada sekarang lirik lagu anak. Jalankan ulang Narasi untuk menulis narasi biasa. ")}
          {captionOff && `Caption ditulis untuk ${audience(!kids)}. Jalankan ulang Caption agar sesuai.`}
        </p>
      )}
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
