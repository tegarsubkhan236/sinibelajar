import { useEffect, useRef, useState } from "react";
import { api, errorText, type Settings, type ToolStatus } from "../api";

const TTS_MODELS = ["s3-pro", "s3-pro-free", "s2.1-pro", "s2.1-pro-free"];

const TOOL_LABELS: Record<string, string> = {
  claude: "Claude Code",
  node: "Node.js",
  ffmpeg: "FFmpeg",
  ffprobe: "ffprobe",
  renderer: "Mesin render",
};

interface Props {
  open: boolean;
  tools: ToolStatus[];
  onClose: () => void;
}

export function SettingsDialog({ open, tools, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [fishKey, setFishKey] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setFishKey("");
      setError(null);
      api.getSettings().then(setSettings, (e) => setError(errorText(e)));
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  async function save() {
    if (!settings) return;
    setSaving(true);
    setError(null);
    try {
      await api.saveSettings(
        settings.tts_model,
        settings.claude_model,
        fishKey.trim() || null,
      );
      onClose();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <dialog ref={ref} className="dialog" onClose={onClose} aria-labelledby="settings-title">
      <h2 id="settings-title">Pengaturan</h2>
      {settings && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void save();
          }}
        >
          <label className="field">
            <span>API key Fish Audio</span>
            <input
              type="password"
              autoComplete="off"
              value={fishKey}
              placeholder={settings.has_fish_key ? "Tersimpan. Isi untuk menggantinya." : "Tempel API key"}
              onChange={(e) => setFishKey(e.target.value)}
            />
            <small>Disimpan di Windows Credential Manager, bukan di file project.</small>
          </label>
          <label className="field">
            <span>Model suara</span>
            <select
              value={settings.tts_model}
              onChange={(e) => setSettings({ ...settings, tts_model: e.target.value })}
            >
              {TTS_MODELS.includes(settings.tts_model) ? null : (
                <option value={settings.tts_model}>{settings.tts_model}</option>
              )}
              {TTS_MODELS.map((m) => (
                <option key={m} value={m}>
                  {m}
                </option>
              ))}
            </select>
            <small>Model berakhiran -free untuk tier developer gratis.</small>
          </label>
          <label className="field">
            <span>Model Claude</span>
            <input
              value={settings.claude_model}
              placeholder="Kosongkan untuk model bawaan Claude Code"
              onChange={(e) => setSettings({ ...settings, claude_model: e.target.value })}
            />
          </label>

          <h3 className="dialog-sub">Alat yang dibutuhkan</h3>
          <ul className="tools">
            {tools.map((t) => (
              <li key={t.name} className={t.ok ? "tool-ok" : "tool-missing"}>
                <span>{TOOL_LABELS[t.name] ?? t.name}</span>
                <span>{t.ok ? "Terpasang" : t.hint}</span>
              </li>
            ))}
          </ul>

          {error && (
            <p className="step-error" role="alert">
              {error}
            </p>
          )}
          <div className="dialog-actions">
            <button type="button" className="btn" onClick={onClose}>
              Tutup
            </button>
            <button type="submit" className="btn btn-primary" disabled={saving}>
              Simpan pengaturan
            </button>
          </div>
        </form>
      )}
      {!settings && error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
    </dialog>
  );
}
