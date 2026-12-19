import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import {
  api,
  errorText,
  type PlaylistListing,
  type Privacy,
  type Project,
  type Uploaded,
  type UploadOptions,
} from "../api";
import {
  DEFAULT_TIME_ZONE,
  MIN_LEAD_MS,
  TIME_ZONES,
  defaultPublishAt,
  describe,
  fromZoneParts,
  isoUtc,
  toZoneParts,
} from "../jadwal";
import { KidsSwitch } from "./KidsSwitch";

type Mode = Privacy | "schedule";

const MODES: { id: Mode; label: string; hint: string }[] = [
  { id: "private", label: "Pribadi", hint: "Hanya kamu yang bisa melihat." },
  { id: "unlisted", label: "Tidak publik", hint: "Siapa pun dengan tautan bisa menonton." },
  { id: "public", label: "Publik", hint: "Langsung tampil di channel." },
  { id: "schedule", label: "Jadwalkan", hint: "Pribadi dulu, lalu publik pada waktu yang dipilih." },
];

const PRIVACY_LABEL: Record<string, string> = {
  private: "Pribadi",
  unlisted: "Tidak publik",
  public: "Publik",
};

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
  const zoneOf = (o: UploadOptions) => o.time_zone || DEFAULT_TIME_ZONE;
  const [mode, setMode] = useState<Mode>(options.publish_at ? "schedule" : options.privacy);
  const [zone, setZone] = useState(zoneOf(options));
  const [date, setDate] = useState(toZoneParts(options.publish_at, zoneOf(options)).date);
  const [time, setTime] = useState(toZoneParts(options.publish_at, zoneOf(options)).time);
  const [synthetic, setSynthetic] = useState(options.synthetic);
  const [error, setError] = useState<string | null>(null);
  const [listing, setListing] = useState<PlaylistListing | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  const [loadingLists, setLoadingLists] = useState(false);

  async function loadPlaylists() {
    setLoadingLists(true);
    setListError(null);
    try {
      setListing(await api.listPlaylists());
    } catch (e) {
      setListError(errorText(e));
    } finally {
      setLoadingLists(false);
    }
  }

  useEffect(() => {
    void loadPlaylists();
  }, []);

  useEffect(() => {
    const z = zoneOf(options);
    const parts = toZoneParts(options.publish_at, z);
    setMode(options.publish_at ? "schedule" : options.privacy);
    setZone(z);
    setDate(parts.date);
    setTime(parts.time);
    setSynthetic(options.synthetic);
  }, [options]);

  async function save(next: UploadOptions) {
    setError(null);
    try {
      await onSave(next);
    } catch (e) {
      setError(errorText(e));
    }
  }

  /** Picking "Jadwalkan" fills in a time at once, so the choice is saved and stays picked. */
  function pickMode(next: Mode) {
    setMode(next);
    if (next !== "schedule") {
      void save({ ...options, privacy: next, publish_at: null, synthetic, time_zone: zone });
      return;
    }
    const kept = options.publish_at && Date.parse(options.publish_at) > Date.now() + MIN_LEAD_MS;
    const at = kept ? options.publish_at! : defaultPublishAt(Date.now());
    const parts = toZoneParts(at, zone);
    setDate(parts.date);
    setTime(parts.time);
    void save({ ...options, privacy: "private", publish_at: at, synthetic, time_zone: zone });
  }

  /** A new date, time or zone is saved only when it is complete and in the future. */
  function pickTime(nextDate: string, nextTime: string, nextZone: string) {
    setDate(nextDate);
    setTime(nextTime);
    setZone(nextZone);
    const ms = fromZoneParts(nextDate, nextTime, nextZone);
    if (ms === null) {
      setError("Pilih tanggal dan jam tayang.");
      return;
    }
    if (ms < Date.now() + MIN_LEAD_MS) {
      setError("Waktu tayang harus di masa depan. Pilih waktu yang lebih lambat.");
      return;
    }
    void save({ ...options, privacy: "private", publish_at: isoUtc(ms), synthetic, time_zone: nextZone });
  }

  function togglePlaylist(id: string, on: boolean) {
    const current = options.playlists ?? [];
    const next = on ? [...current.filter((p) => p !== id), id] : current.filter((p) => p !== id);
    void save({ ...options, time_zone: zone, playlists: next });
  }

  function pickSynthetic(next: boolean) {
    setSynthetic(next);
    void save({ ...options, synthetic: next, time_zone: zone });
  }

  const today = toZoneParts(isoUtc(Date.now()), zone).date;
  const savedPast =
    mode === "schedule" && !!options.publish_at && Date.parse(options.publish_at) < Date.now() + MIN_LEAD_MS;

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
              onChange={() => pickMode(m.id)}
            />
            <span>
              {m.label}
              <small>{m.hint}</small>
            </span>
          </label>
        ))}
      </fieldset>

      {mode === "schedule" && (
        <div className="upload-schedule">
          <div className="field-row">
            <label className="field">
              <span>Tanggal tayang</span>
              <input
                type="date"
                value={date}
                min={today}
                required
                onChange={(e) => pickTime(e.target.value, time, zone)}
              />
            </label>
            <label className="field">
              <span>Jam</span>
              <input
                type="time"
                value={time}
                step={60}
                required
                onChange={(e) => pickTime(date, e.target.value, zone)}
              />
            </label>
            <label className="field">
              <span>Zona waktu</span>
              <select value={zone} onChange={(e) => pickTime(date, time, e.target.value)}>
                {TIME_ZONES.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
          {options.publish_at && !savedPast && (
            <p className="hint">
              Video diunggah sebagai Pribadi, lalu YouTube menayangkannya sebagai Publik pada{" "}
              <strong>{describe(options.publish_at, zone)}</strong>.
            </p>
          )}
          {savedPast && (
            <p className="step-error" role="alert">
              Waktu tayang yang tersimpan sudah lewat. Pilih waktu baru sebelum mengunggah.
            </p>
          )}
        </div>
      )}

      <fieldset className="upload-modes upload-playlists">
        <legend>Playlist</legend>
        {loadingLists && !listing && <p className="hint">Memuat playlist channel…</p>}
        {listError && (
          <p className="step-error" role="alert">
            Daftar playlist tidak bisa dimuat: {listError}
          </p>
        )}
        {listing && listing.playlists.length === 0 && (
          <p className="hint">Channel ini belum punya playlist. Buat dulu di YouTube Studio, lalu muat ulang.</p>
        )}
        {listing?.playlists.map((pl) => (
          <label key={pl.id} className="upload-check">
            <input
              type="checkbox"
              checked={(options.playlists ?? []).includes(pl.id)}
              onChange={(e) => togglePlaylist(pl.id, e.target.checked)}
            />
            <span>
              {pl.title}
              <small>
                {PRIVACY_LABEL[pl.privacy] ?? pl.privacy}, {pl.count} video
              </small>
            </span>
          </label>
        ))}
        {listing &&
          (options.playlists ?? [])
            .filter((id) => !listing.playlists.some((pl) => pl.id === id))
            .map((id) => (
              <label key={id} className="upload-check">
                <input type="checkbox" checked onChange={() => togglePlaylist(id, false)} />
                <span>
                  Playlist yang tidak ditemukan
                  <small>Mungkin sudah dihapus di YouTube Studio. Hapus centangnya.</small>
                </span>
              </label>
            ))}
        {listing && !listing.can_add && (options.playlists ?? []).length > 0 && (
          <p className="notice" role="status">
            Channel ini terhubung sebelum ada fitur playlist, jadi aplikasi belum boleh mengisi playlist.
            Putuskan lalu hubungkan lagi channel YouTube di Pengaturan, dan setujui semua izin.
          </p>
        )}
        <small className="muted">
          Video dimasukkan ke playlist yang dicentang setelah diunggah atau diperbarui.{" "}
          <button type="button" className="btn btn-quiet" disabled={loadingLists} onClick={() => void loadPlaylists()}>
            Muat ulang daftar
          </button>
        </small>
      </fieldset>

      <label className="upload-check">
        <input
          type="checkbox"
          checked={synthetic}
          onChange={(e) => pickSynthetic(e.target.checked)}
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
      {uploaded?.playlist_note && (
        <p className="notice" role="status">
          Video terunggah, tetapi {uploaded.playlist_note}
        </p>
      )}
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
