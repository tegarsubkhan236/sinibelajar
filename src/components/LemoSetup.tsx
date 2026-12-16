import { useEffect, useState } from "react";
import {
  api,
  errorText,
  onLemoInstallFinished,
  onLemoInstallProgress,
  type LemoStatus,
  type Settings,
} from "../api";

export const LEMO_CONSENT_TEXT =
  "Claude akan menjalankan perintah di komputer Anda untuk membuat video ini: memasang paket di folder Lemo, menjalankan browser dan ffmpeg. Ia diminta bekerja hanya di folder Lemo, tetapi izin ini tidak dibatasi oleh sistem. Satu video bisa memakan 10 sampai 60 menit dan beberapa dolar kredit Claude. Anda bisa membatalkan kapan saja.";

export const LEMO_COST_NOTE =
  "Uji coba: film 20 detik, 13 menit, sekitar $2,26. Video panjang bisa jauh lebih mahal.";

const LIBRARY_TEXT = {
  missing: "Belum terpasang",
  ready: "Terpasang",
  outdated: "Versi lama, perlu diperbarui",
} as const;

interface Props {
  settings: Settings;
  onChange: (s: Settings) => void;
}

/** Settings section for the Lemo engine: tools, install/update, budget cap and consent. */
export function LemoSetup({ settings, onChange }: Props) {
  const [status, setStatus] = useState<LemoStatus | null>(null);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<{ value: number; message: string } | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = () => api.getLemoStatus().then(setStatus, (e) => setError(errorText(e)));

  useEffect(() => {
    void refresh();
    const subs = [
      onLemoInstallProgress((p) => setProgress(p)),
      onLemoInstallFinished((err) => {
        setInstalling(false);
        setProgress(null);
        setError(err);
        void refresh();
      }),
    ];
    return () => {
      subs.forEach((s) => void s.then((off) => off()));
    };
  }, []);

  async function install() {
    setError(null);
    setInstalling(true);
    setProgress({ value: 0, message: "Memulai…" });
    try {
      await api.installLemo();
    } catch (e) {
      setInstalling(false);
      setProgress(null);
      setError(errorText(e));
    }
  }

  const missing = status?.tools.filter((t) => !t.ok) ?? [];

  return (
    <>
      <h3 className="dialog-sub">Mode Lemo (video sinematik)</h3>
      <p className="muted">
        Claude menulis dan menjalankan kode animasi sungguhan (canvas, WebGL) memakai pustaka Lemo. Hasilnya
        jauh lebih hidup dari mode cepat, tetapi lambat dan memakan kredit Claude. {LEMO_COST_NOTE}
      </p>
      {status && (
        <ul className="tools">
          {status.tools.map((t) => (
            <li key={t.name} className={t.ok ? "tool-ok" : "tool-missing"}>
              <span>{t.name}</span>
              <span>{t.ok ? "Terpasang" : t.hint}</span>
            </li>
          ))}
          <li className={status.library === "ready" ? "tool-ok" : "tool-missing"}>
            <span>Pustaka Lemo</span>
            <span>{LIBRARY_TEXT[status.library]}</span>
          </li>
          <li className={status.deps ? "tool-ok" : "tool-missing"}>
            <span>Paket pendukung</span>
            <span>{status.deps ? "Terpasang" : "Belum terpasang"}</span>
          </li>
        </ul>
      )}
      <div className="yt-actions">
        <button
          type="button"
          className="btn"
          disabled={installing || !status || missing.length > 0}
          title={missing.length > 0 ? "Lengkapi alat yang belum terpasang dulu" : undefined}
          onClick={() => void install()}
        >
          {!status || status.library === "missing" ? "Pasang Lemo" : "Perbarui Lemo"}
        </button>
        {installing && (
          <>
            <span className="muted" role="status">
              {progress?.message ?? "Memasang…"}
              {progress ? ` (${Math.round(progress.value * 100)}%)` : ""}
            </span>
            <button type="button" className="btn" onClick={() => void api.cancelJob()}>
              Batal
            </button>
          </>
        )}
      </div>
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
      <label className="field">
        <span>Batas biaya per video (USD)</span>
        <input
          type="number"
          min={1}
          max={50}
          step={1}
          value={settings.lemo_budget_usd}
          onChange={(e) => onChange({ ...settings, lemo_budget_usd: Number(e.target.value) })}
        />
        <small>Claude berhenti bila biaya mencapai batas ini (1 sampai 50).</small>
      </label>
      <label className="upload-check">
        <input
          type="checkbox"
          checked={settings.lemo_consent}
          onChange={(e) => onChange({ ...settings, lemo_consent: e.target.checked })}
        />
        <span>
          Saya mengizinkan Claude menjalankan perintah untuk video Lemo
          <small>{LEMO_CONSENT_TEXT}</small>
        </span>
      </label>
    </>
  );
}
