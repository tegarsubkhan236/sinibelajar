import { useEffect, useRef, useState } from "react";
import { api, errorText, type LemoRun, type Settings } from "../api";
import { LEMO_CONSENT_TEXT, LEMO_COST_NOTE } from "./LemoSetup";

interface Props {
  open: boolean;
  styleName: string;
  lastRun: LemoRun | null;
  onCancel: () => void;
  /** Called after the consent (if it was missing) is saved. */
  onConfirm: () => void;
}

function lastRunText(run: LemoRun): string {
  const minutes = Math.max(1, Math.round(run.seconds / 60));
  const cost = run.cost_known ? `$${run.cost_usd.toFixed(2)}` : "biaya tidak diketahui";
  return run.ok
    ? `Terakhir: ${minutes} mnt, ${cost}`
    : `Terakhir gagal setelah ${minutes} mnt, ${cost}: ${run.error ?? "tanpa keterangan"}`;
}

/** Asks before a Lemo video run: it is slow and costs real Claude credit. */
export function LemoConfirm({ open, styleName, lastRun, onCancel, onConfirm }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [agree, setAgree] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setError(null);
      setAgree(false);
      api.getSettings().then(setSettings, (e) => setError(errorText(e)));
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  const needsConsent = settings !== null && !settings.lemo_consent;

  async function confirm() {
    if (!settings) return;
    setBusy(true);
    setError(null);
    try {
      if (needsConsent) {
        await api.saveSettings(
          settings.tts_model,
          settings.claude_model,
          settings.learn_from_channel,
          settings.claude_reads_skills,
          settings.lemo_budget_usd,
          true,
          null,
          settings.gemini_image_model,
          null,
          false,
        );
      }
      onConfirm();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <dialog ref={ref} className="dialog" onClose={onCancel} aria-labelledby="lemo-confirm-title">
      <h2 id="lemo-confirm-title">Buat video dengan Lemo?</h2>
      {settings && (
        <>
          <ul className="lemo-facts">
            <li>
              Gaya film: <strong>{styleName}</strong>
            </li>
            <li>
              Batas biaya: <strong>${settings.lemo_budget_usd.toFixed(2)}</strong>, Claude berhenti bila
              tercapai
            </li>
            {lastRun && <li>{lastRunText(lastRun)}</li>}
            <li>Tidak bisa dijeda, hanya dibatalkan. Hasil sebagian disimpan untuk dilanjutkan.</li>
          </ul>
          <p className="muted">{LEMO_COST_NOTE}</p>
          {needsConsent && (
            <label className="upload-check">
              <input type="checkbox" checked={agree} onChange={(e) => setAgree(e.target.checked)} />
              <span>
                Saya mengizinkan Claude menjalankan perintah untuk video Lemo
                <small>{LEMO_CONSENT_TEXT}</small>
              </span>
            </label>
          )}
        </>
      )}
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
      <div className="dialog-actions">
        <button type="button" className="btn" onClick={onCancel}>
          Batal
        </button>
        <button
          type="button"
          className="btn btn-primary"
          disabled={busy || !settings || (needsConsent && !agree)}
          onClick={() => void confirm()}
        >
          Buat video
        </button>
      </div>
    </dialog>
  );
}
