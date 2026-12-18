import { useEffect, useRef, useState } from "react";
import { api, errorText, type Settings, type ToolStatus, type YoutubeStatus } from "../api";

import { LemoSetup } from "./LemoSetup";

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
  const [geminiKey, setGeminiKey] = useState("");
  const [forgetGemini, setForgetGemini] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [yt, setYt] = useState<YoutubeStatus | null>(null);
  const [ytId, setYtId] = useState("");
  const [ytSecret, setYtSecret] = useState("");
  const [ytBusy, setYtBusy] = useState<"save" | "connect" | "disconnect" | null>(null);
  const [ytError, setYtError] = useState<string | null>(null);
  const [lf, setLf] = useState<boolean | null>(null);
  const [lfBusy, setLfBusy] = useState<"connect" | "disconnect" | null>(null);
  const [lfError, setLfError] = useState<string | null>(null);

  useEffect(() => {
    api.lottiefilesStatus().then((s) => setLf(s.connected), () => setLf(false));
  }, []);

  async function lfRun(kind: "connect" | "disconnect", action: () => Promise<{ connected: boolean }>) {
    setLfBusy(kind);
    setLfError(null);
    try {
      setLf((await action()).connected);
    } catch (e) {
      setLfError(typeof e === "string" ? e : String(e));
    } finally {
      setLfBusy(null);
    }
  }

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      setFishKey("");
      setGeminiKey("");
      setForgetGemini(false);
      setError(null);
      setYtSecret("");
      setYtError(null);
      api.getSettings().then(setSettings, (e) => setError(errorText(e)));
      api.getYoutubeStatus().then(
        (s) => {
          setYt(s);
          setYtId(s.client_id);
        },
        (e) => setYtError(errorText(e)),
      );
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  async function ytRun<T>(kind: "save" | "connect" | "disconnect", action: () => Promise<T>) {
    setYtBusy(kind);
    setYtError(null);
    try {
      await action();
      setYt(await api.getYoutubeStatus());
    } catch (e) {
      setYtError(errorText(e));
    } finally {
      setYtBusy(null);
    }
  }

  async function save() {
    if (!settings) return;
    setSaving(true);
    setError(null);
    try {
      await api.saveSettings(
        settings.tts_model,
        settings.claude_model,
        settings.learn_from_channel,
        settings.claude_reads_skills,
        settings.lemo_budget_usd,
        settings.lemo_consent,
        fishKey.trim() || null,
        settings.gemini_image_model,
        forgetGemini ? null : geminiKey.trim() || null,
        forgetGemini,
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
          <h3 className="dialog-sub">Aktor anime (Gemini)</h3>
          <p className="muted">
            Dengan API key Gemini, langkah Aktor membuat gambar anime: satu lembar karakter dan lima
            ekspresi dengan mulut terbuka dan tertutup, sekitar 11 gambar per aktor yang dibayar ke
            Google. Tanpa kunci, aktor tetap digambar oleh Claude.
          </p>
          <label className="field">
            <span>API key Gemini</span>
            <input
              type="password"
              autoComplete="off"
              value={geminiKey}
              disabled={forgetGemini}
              placeholder={settings.has_gemini_key ? "Tersimpan. Isi untuk menggantinya." : "Tempel API key dari Google AI Studio"}
              onChange={(e) => setGeminiKey(e.target.value)}
            />
            <small>Disimpan di Windows Credential Manager, bukan di file project.</small>
          </label>
          {settings.has_gemini_key && (
            <label className="upload-check">
              <input type="checkbox" checked={forgetGemini} onChange={(e) => setForgetGemini(e.target.checked)} />
              <span>
                Hapus API key Gemini
                <small>Aktor berikutnya kembali digambar oleh Claude.</small>
              </span>
            </label>
          )}
          <label className="field">
            <span>Model gambar Gemini</span>
            <input
              value={settings.gemini_image_model}
              placeholder="gemini-nano-banana-2.1"
              onChange={(e) => setSettings({ ...settings, gemini_image_model: e.target.value })}
            />
            <small>Kosongkan untuk model bawaan. Model lain memakai harga yang lain.</small>
          </label>
          <label className="field">
            <span>Model Claude</span>
            <input
              value={settings.claude_model}
              placeholder="Kosongkan untuk model bawaan Claude Code"
              onChange={(e) => setSettings({ ...settings, claude_model: e.target.value })}
            />
          </label>

          <label className="upload-check">
            <input
              type="checkbox"
              checked={settings.learn_from_channel}
              onChange={(e) => setSettings({ ...settings, learn_from_channel: e.target.checked })}
            />
            <span>
              Belajar dari video terbaik channel
              <small>
                Judul dan hook dari tiga video yang paling banyak ditonton ditambahkan ke prompt
                narasi dan caption. Berlaku setelah ada minimal tiga video dengan angka.
              </small>
            </span>
          </label>

          <label className="upload-check">
            <input
              type="checkbox"
              checked={settings.claude_reads_skills}
              onChange={(e) => setSettings({ ...settings, claude_reads_skills: e.target.checked })}
            />
            <span>
              Claude membaca skill saat membuat animasi
              <small>
                Hasil animasi lebih baik, tetapi lebih lambat dan memakai lebih banyak token. Jika
                dimatikan, isi panduan gaya ditempel langsung ke prompt.
              </small>
            </span>
          </label>

          <h3 className="dialog-sub">YouTube</h3>
          {yt?.connected ? (
            <div className="yt-status">
              <p>
                Terhubung ke channel <strong>{yt.channel?.title ?? "Anda"}</strong>.
              </p>
              <button
                type="button"
                className="btn"
                disabled={ytBusy !== null}
                onClick={() => void ytRun("disconnect", () => api.disconnectYoutube())}
              >
                Putuskan
              </button>
            </div>
          ) : (
            <p className="muted">Belum terhubung. Isi kunci dari Google Cloud, lalu hubungkan.</p>
          )}
          <label className="field">
            <span>Client ID Google</span>
            <input
              autoComplete="off"
              value={ytId}
              placeholder="xxxx.apps.googleusercontent.com"
              onChange={(e) => setYtId(e.target.value)}
            />
          </label>
          <label className="field">
            <span>Client secret Google</span>
            <input
              type="password"
              autoComplete="off"
              value={ytSecret}
              placeholder={yt?.has_client ? "Tersimpan. Isi untuk menggantinya." : "Tempel Client secret"}
              onChange={(e) => setYtSecret(e.target.value)}
            />
            <small>
              Dibuat sekali di Google Cloud Console (OAuth client bertipe Desktop app, YouTube Data API v3
              aktif). Disimpan di Windows Credential Manager.
            </small>
          </label>
          <div className="yt-actions">
            <button
              type="button"
              className="btn"
              disabled={ytBusy !== null || !ytId.trim()}
              onClick={() =>
                void ytRun("save", async () => {
                  await api.saveYoutubeClient(ytId, ytSecret.trim() || null);
                  setYtSecret("");
                })
              }
            >
              Simpan kunci Google
            </button>
            {!yt?.connected &&
              (ytBusy === "connect" ? (
                <>
                  <span className="muted" role="status">
                    Selesaikan login di browser…
                  </span>
                  <button type="button" className="btn" onClick={() => void api.cancelJob()}>
                    Batal
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={ytBusy !== null || !yt?.has_client}
                  title={yt?.has_client ? undefined : "Simpan kunci Google dulu"}
                  onClick={() => void ytRun("connect", () => api.connectYoutube())}
                >
                  Hubungkan channel
                </button>
              ))}
          </div>
          {ytError && (
            <p className="step-error" role="alert">
              {ytError}
            </p>
          )}

          <h3 className="dialog-sub">LottieFiles</h3>
          <p className="muted">
            Dengan akun LottieFiles, aplikasi mencari animasi gratis sendiri untuk setiap adegan dan
            menyimpannya di Pustaka aset. Login di browser; kata sandi tidak disimpan di aplikasi ini.
          </p>
          <div className="yt-actions">
            {lf ? (
              <>
                <span>Terhubung.</span>
                <button
                  type="button"
                  className="btn"
                  disabled={lfBusy !== null}
                  onClick={() => void lfRun("disconnect", () => api.disconnectLottiefiles())}
                >
                  Putuskan
                </button>
              </>
            ) : lfBusy === "connect" ? (
              <>
                <span className="muted" role="status">
                  Selesaikan login di browser…
                </span>
                <button type="button" className="btn" onClick={() => void api.cancelJob()}>
                  Batal
                </button>
              </>
            ) : (
              <button
                type="button"
                className="btn btn-primary"
                disabled={lfBusy !== null}
                onClick={() => void lfRun("connect", () => api.connectLottiefiles())}
              >
                Hubungkan LottieFiles
              </button>
            )}
          </div>
          {lfError && (
            <p className="step-error" role="alert">
              {lfError}
            </p>
          )}

          <LemoSetup settings={settings} onChange={setSettings} />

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
