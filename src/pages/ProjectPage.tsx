import { convertFileSrc } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  errorText,
  IMPLEMENTED,
  STEPS,
  type JobProgress,
  type NarrationStyle,
  type ProjectView,
  type Step,
  type Workspace,
} from "../api";
import type { Go, StartJob } from "../App";
import { CaptionEditor } from "../components/CaptionEditor";
import { CastPanel, speakersOf } from "../components/CastPanel";
import { StepCard } from "../components/StepCard";
import { Stepper } from "../components/Stepper";
import { useConfirm } from "../components/ConfirmDialog";
import { ThumbnailPanel } from "../components/ThumbnailPanel";
import { UploadPanel } from "../components/UploadPanel";
import { KidsSwitch } from "../components/KidsSwitch";
import { SongPanel } from "../components/SongPanel";
import { formatDuration, initialStep, pipelineCells, previewFile } from "../lib/pipeline";

const NARRATION_STYLES: { id: NarrationStyle; label: string; hint: string }[] = [
  {
    id: "biasa",
    label: "Biasa",
    hint: "Mengikuti aturan narasi workspace saja, seperti selama ini.",
  },
  {
    id: "cerita",
    label: "Cerita santai (gaya Shorts 3D)",
    hint: "Dibuka dengan kail, menyapa \"kamu\", kalimat sangat pendek, tahap demi tahap dengan masalah lalu solusi, ditutup satu pertanyaan. Shorts 9:16 paling lama 3 menit.",
  },
];

const COPY: Record<Step, { title: string; hint: string; run: string; rerun: string }> = {
  narration: {
    title: "Narasi",
    hint: "Tulis prompt, lalu AI menyusun adegan dan teks yang akan dibacakan.",
    run: "Buat narasi",
    rerun: "Buat ulang narasi",
  },
  cast: {
    title: "Aktor",
    hint: "Setiap tokoh di percakapan diperankan satu aktor: yang namanya sudah ada di workspace dipakai lagi, yang belum dibuat otomatis lengkap dengan ilustrasinya. Ganti aktor, pilih suara, atau minta gambar ulang di bawah.",
    run: "Buat aktor",
    rerun: "Perbarui aktor",
  },
  audio: {
    title: "Suara",
    hint: "Setiap adegan dibacakan oleh Fish Audio. Di percakapan, tiap baris memakai suara aktornya.",
    run: "Buat suara",
    rerun: "Buat ulang suara",
  },
  video: {
    title: "Video",
    hint: "Animasi dibuat dari narasi dan durasi suaranya. Adegan yang teksnya tidak berubah dipakai ulang tanpa memanggil Claude.",
    run: "Buat video",
    rerun: "Buat ulang video",
  },
  combine: {
    title: "Gabung",
    hint: "Video dan suara disatukan menjadi satu file.",
    run: "Gabungkan",
    rerun: "Gabungkan ulang",
  },
  caption: {
    title: "Caption",
    hint: "Judul, deskripsi, dan hashtag untuk memposting video, dibuat dari narasi. Pilih satu gaya, lalu edit bila perlu.",
    run: "Buat caption",
    rerun: "Buat ulang caption",
  },
  upload: {
    title: "Unggah ke YouTube",
    hint: "Video akhir dan caption yang dipilih diunggah ke channel yang terhubung di Pengaturan.",
    run: "Unggah",
    rerun: "Unggah lagi",
  },
};

/** A kids project is a song: the first step writes lyrics and the audio step uses the uploaded song. */
const KIDS_COPY: Partial<Record<Step, { title: string; hint: string; run: string; rerun: string }>> = {
  narration: {
    title: "Lirik lagu",
    hint: "Tulis tema lagunya, lalu Claude menulis lagu anak baru: judul, gaya musik, dan lirik per bagian (bait, reff), masing-masing dengan adegannya.",
    run: "Buat lirik lagu",
    rerun: "Buat ulang lirik lagu",
  },
  cast: {
    title: "Aktor",
    hint: "Lagu anak tidak memakai aktor, jadi langkah ini langsung selesai.",
    run: "Lanjutkan",
    rerun: "Lanjutkan lagi",
  },
  audio: {
    title: "Lagu",
    hint: "Lagunya Anda buat sendiri di AI Song Maker dari lirik dan gaya musik di bawah. Setelah diunggah, aplikasi memotongnya per bagian lagu untuk adegan dan lirik di layar.",
    run: "Pakai lagu",
    rerun: "Pakai ulang lagu",
  },
};

/** Steps that "Jalankan semua" goes through. Upload stays a deliberate click. */
const AUTO: Step[] = ["narration", "cast", "audio", "video", "combine", "caption"];

interface Props {
  ws: string;
  id: string;
  go: Go;
  job: JobProgress | null;
  /** Bumps each time a job finishes, to reload the project. */
  tick: number;
  startJob: StartJob;
}

export function ProjectPage({ ws, id, go, job, tick, startJob }: Props) {
  const [view, setView] = useState<ProjectView | null>(null);
  const [workspace, setWorkspace] = useState<Workspace | null>(null);
  const [sel, setSel] = useState<Step | null>(null);
  const [prompt, setPrompt] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [confirm, confirmDialog] = useConfirm();
  const promptLoadedFor = useRef<string | null>(null);
  const [chain, setChain] = useState(false);
  const jobRef = useRef(job);
  jobRef.current = job;

  const load = useCallback(async () => {
    try {
      const v = await api.getProject(ws, id);
      setView(v);
      if (promptLoadedFor.current !== id) {
        promptLoadedFor.current = id;
        setPrompt(v.project.prompt);
      }
    } catch (e) {
      setError(errorText(e));
    }
  }, [ws, id]);

  useEffect(() => {
    void load();
  }, [load, tick]);

  useEffect(() => {
    api.listWorkspaces().then(
      (all) => {
        const found = all.find((w) => w.id === ws);
        setWorkspace(found ?? null);
      },
      () => undefined,
    );
  }, [ws]);

  async function pickStyle(style: NarrationStyle) {
    setError(null);
    try {
      setView(await api.setNarrationStyle(ws, id, style));
    } catch (e) {
      setError(errorText(e));
    }
  }

  const busy = job !== null;
  const runningStep: Step | null = job && job.project === id ? job.step : null;

  // Follow the step that is running (also when "Jalankan semua" moves to the next one).
  useEffect(() => {
    if (runningStep) setSel(runningStep);
  }, [runningStep]);

  // "Jalankan semua": each time the project reloads after a step, start the next one that is
  // not done. A step that failed (or was cancelled) records its error, which ends the chain.
  useEffect(() => {
    if (!chain || !view || jobRef.current) return;
    const next = AUTO.find((s) => view.project.steps[s].status !== "done");
    if (!next || view.project.steps[next].error || (next === "narration" && !prompt.trim())) {
      setChain(false);
      return;
    }
    void run(next).then((ok) => {
      if (!ok) setChain(false);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, chain]);

  function startChain() {
    if (!view) return;
    const next = AUTO.find((s) => view.project.steps[s].status !== "done");
    if (!next) return;
    if (next === "narration" && !prompt.trim()) {
      setError("Tulis prompt dulu");
      return;
    }
    if (
      view.caption &&
      view.project.steps.caption.status === "stale" &&
      !window.confirm(
        "Caption yang kedaluwarsa akan dibuat ulang dan hasil editan Anda diganti. Lanjutkan?",
      )
    ) {
      return;
    }
    setChain(true);
    void run(next).then((ok) => {
      if (!ok) setChain(false);
    });
  }

  function stopChain() {
    setChain(false);
    void api.cancelJob();
  }

  async function removeProject(name: string) {
    const yes = await confirm({
      title: "Hapus project?",
      message: (
        <p>
          Project <strong>{name}</strong> dan semua hasilnya (narasi, suara, video, thumbnail) dihapus dari
          komputer ini. Video yang sudah ada di YouTube tidak ikut terhapus.
        </p>
      ),
      confirmLabel: "Hapus project",
      danger: true,
    });
    if (!yes) return;
    try {
      await api.deleteProject(ws, id);
      go({ page: "workspace", ws });
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function run(step: Step): Promise<boolean> {
    setError(null);
    if (
      step === "upload" &&
      view?.youtube_video &&
      !view.upload_updates &&
      !window.confirm(
        "Videonya sudah dibuat ulang sejak diunggah, dan YouTube tidak bisa mengganti isi video. Ini akan menjadi video baru di channel; video lama tetap ada sampai Anda menghapusnya di YouTube Studio. Lanjutkan?",
      )
    ) {
      return false;
    }
    try {
      await startJob(ws, id, step, step === "narration" ? prompt : null);
      return true;
    } catch (e) {
      setError(errorText(e));
      return false;
    }
  }

  async function setAudience(forKids: boolean) {
    const v = await api.setProjectAudience(ws, id, forKids);
    setView(v);
  }

  if (!view) {
    return error ? (
      <p className="step-error" role="alert">
        {error}
      </p>
    ) : (
      <p className="muted">Memuat…</p>
    );
  }

  const { project, scenes } = view;
  const current: Step = sel ?? initialStep(project, runningStep);
  const preview = previewFile(project, { final: view.final_version, video: view.video_version });
  const previewVersion = preview === "final" ? view.final_version : view.video_version;
  const audioSecs = view.audio.reduce((n, t) => n + t.duration_secs, 0);
  const poster =
    view.thumbnail_version !== null
      ? `${convertFileSrc(`${view.dir}/thumbnail.jpg`)}?v=${view.thumbnail_version}`
      : undefined;

  return (
    <>
      <div className="page-head">
        <h1>{project.name}</h1>
        <div className="form-actions">
          <button
            type="button"
            className="btn btn-quiet btn-danger-quiet"
            disabled={busy || chain}
            title={busy ? "Tunggu proses yang berjalan selesai" : undefined}
            onClick={() => void removeProject(project.name)}
          >
            Hapus project
          </button>
          {AUTO.some((s) => project.steps[s].status !== "done") &&
            (chain ? (
              <button type="button" className="btn" onClick={stopChain}>
                Hentikan antrean
              </button>
            ) : (
              <button type="button" className="btn btn-primary" disabled={busy} onClick={startChain}>
                Jalankan semua
              </button>
            ))}
        </div>
      </div>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      {AUTO.some((s) => project.steps[s].status !== "done") && (
        <p className="muted chain-note">
          "Jalankan semua": narasi, aktor, sampai caption berurutan tanpa menunggu. Berhenti bila ada langkah
          gagal. Unggah tetap Anda tekan sendiri.
        </p>
      )}

      {current !== "upload" && <KidsSwitch project={project} busy={busy} onChange={setAudience} />}

      <Stepper
        cells={pipelineCells(project, runningStep)}
        selected={current}
        onSelect={setSel}
      />

      <div className="project-grid">
        <div className="project-main">
        {STEPS.map((step, i) => {
          if (step !== current) return null;
          const state = project.steps[step];
          // Mirrors pipeline::can_run: combine may use a video that is out of date.
          const before = STEPS[i - 1];
          const unlocked =
            i === 0 ||
            (step === "combine"
              ? project.steps.video.status !== "empty" && project.steps.audio.status === "done"
              : project.steps[before].status === "done");
          const running = job?.project === id && job.step === step;
          const copy = (project.for_kids && KIDS_COPY[step]) || COPY[step];
          return (
            <StepCard
              key={step}
              title={copy.title}
              hint={copy.hint}
              status={state.status}
              unlocked={unlocked}
              available={IMPLEMENTED.includes(step)}
              busy={busy}
              running={running}
              progress={running ? job : null}
              error={state.error}
              runLabel={copy.run}
              rerunLabel={
                step === "upload"
                  ? view.upload_updates
                    ? "Perbarui di YouTube"
                    : "Unggah video baru"
                  : copy.rerun
              }
              runDisabledReason={
                step === "narration" && !prompt.trim() ? "Tulis prompt dulu" : undefined
              }
              onRun={() => void run(step)}
              onCancel={() => void api.cancelJob()}
            >
              {step === "cast" && view.scenes.length > 0 && (
                <CastPanel
                  ws={ws}
                  id={id}
                  view={view}
                  busy={busy}
                  tick={tick}
                  onView={setView}
                />
              )}
              {step === "audio" && view.song && (
                <SongPanel ws={ws} id={id} view={view} song={view.song} busy={busy} onView={setView} />
              )}
              {step === "audio" && project.for_kids && !view.song && scenes.length > 0 && (
                <p className="notice">
                  Narasi project ini belum berupa lirik lagu. Jalankan ulang langkah pertama untuk menulis lirik
                  lagu anak.
                </p>
              )}
              {step === "audio" && view.audio.length > 0 && (
                <ol className="tracks" aria-label="Suara per adegan">
                  {view.audio.map((track, n) => (
                    <li key={track.file}>
                      <span className="track-title">
                        {scenes[n]?.title || `Adegan ${n + 1}`}
                        <small>{track.duration_secs.toFixed(1)} detik</small>
                      </span>
                      <audio
                        controls
                        preload="metadata"
                        src={convertFileSrc(`${view.dir}/audio/${track.file}`)}
                      />
                    </li>
                  ))}
                </ol>
              )}
              {step === "caption" && view.caption && view.caption.options.length > 0 && (
                <CaptionEditor
                  caption={view.caption}
                  onSave={async (file) => {
                    const saved = await api.saveCaption(ws, id, file);
                    // Keep the loaded copy current: the editor is rebuilt when the step is shown again.
                    setView((v) => (v ? { ...v, caption: saved } : v));
                  }}
                />
              )}
              {step === "upload" && unlocked && (
                <UploadPanel
                  project={project}
                  busy={busy}
                  onAudience={setAudience}
                  options={view.upload_options}
                  uploaded={view.youtube_video}
                  updates={view.upload_updates}
                  onExport={() => api.exportPackage(ws, id)}
                  onSave={async (options) => {
                    const saved = await api.saveUploadOptions(ws, id, options);
                    setView((v) => (v ? { ...v, upload_options: saved } : v));
                  }}
                />
              )}
              {step === "combine" && unlocked && project.steps.video.status === "stale" && (
                <p className="notice">
                  Video belum disesuaikan dengan suara terbaru. Hasilnya tetap dibuat: video diperpanjang
                  (frame terakhir ditahan) atau dipotong mengikuti suara, tetapi gambar tiap adegan bisa
                  tidak pas dengan suaranya. Buat ulang video kalau ingin pas.
                </p>
              )}
              {step === "video" && view.scenes_rewrite_all && (
                <p className="notice">
                  Semua adegan akan ditulis ulang sekali menjadi adegan 3D, karena dibuat dengan versi lama aplikasi.
                </p>
              )}
              {step === "narration" && (
                <>
                  {workspace && !workspace.dialogue && !project.for_kids && (
                    <fieldset className="upload-modes narration-styles">
                      <legend>Gaya narasi</legend>
                      {NARRATION_STYLES.map((g) => (
                        <label key={g.id} className="upload-mode">
                          <input
                            type="radio"
                            name="narration-style"
                            checked={view.project.narration_style === g.id}
                            disabled={running}
                            onChange={() => void pickStyle(g.id)}
                          />
                          <span>
                            {g.label}
                            <small>{g.hint}</small>
                          </span>
                        </label>
                      ))}
                      {scenes.length > 0 && (
                        <small className="muted">Gaya baru dipakai saat narasi dibuat lagi.</small>
                      )}
                    </fieldset>
                  )}
                  <label className="field">
                    <span>{project.for_kids ? "Tema lagu" : "Prompt narasi"}</span>
                    <textarea
                      rows={4}
                      value={prompt}
                      disabled={running}
                      placeholder={
                        project.for_kids
                          ? "Contoh: Lagu tentang berhitung satu sampai sepuluh dengan buah-buahan."
                          : "Contoh: Jelaskan bagaimana tumbuhan membuat makanannya sendiri."
                      }
                      onChange={(e) => setPrompt(e.target.value)}
                    />
                  </label>
                  {view.song && (
                    <p className="song-title">
                      Lagu: <strong>{view.song.title}</strong>
                    </p>
                  )}
                  {scenes.length > 0 && (
                    <ol className="scenes" aria-label="Adegan">
                      {scenes.map((s, n) => (
                        <li key={n}>
                          <h4>{s.title || `Adegan ${n + 1}`}</h4>
                          {s.sung && s.lines ? (
                            <p className="lyrics">
                              {s.lines.map((l, k) => (
                                <span key={k}>
                                  {l.text}
                                  <br />
                                </span>
                              ))}
                            </p>
                          ) : s.lines && s.lines.length > 0 ? (
                            <dl className="dialogue">
                              {s.lines.map((l, k) => (
                                <div key={k} className="dialogue-line">
                                  <dt>{l.speaker}</dt>
                                  <dd>{l.text}</dd>
                                </div>
                              ))}
                            </dl>
                          ) : (
                            <p>{s.narration}</p>
                          )}
                          <p className="scene-visual">Visual: {s.visual}</p>
                        </li>
                      ))}
                    </ol>
                  )}
                </>
              )}
            </StepCard>
          );
        })}
        </div>

        <aside className="card panel preview" aria-label="Pratinjau">
          <h3>Pratinjau</h3>
          {preview ? (
            <video
              key={`${preview}-${previewVersion}`}
              className="player"
              poster={poster}
              controls
              preload="metadata"
              src={`${convertFileSrc(`${view.dir}/${preview}.mp4`)}?v=${previewVersion}`}
            />
          ) : (
            <div className="player player-empty">Video akan tampil di sini</div>
          )}
          {preview === "video" && view.final_version !== null && (
            <p className="notice">
              Video gabungan sudah usang; yang tampil adalah video tanpa suara. Gabungkan ulang untuk
              memperbarui.
            </p>
          )}
          {preview === "final" && (
            <button
              type="button"
              className="btn btn-quiet"
              onClick={() =>
                void revealItemInDir(`${view.dir}\\final.mp4`).catch((e) => setError(errorText(e)))
              }
            >
              Buka folder
            </button>
          )}
          {project.fallback_scenes.length > 0 && (
            <p className="notice">
              Adegan {project.fallback_scenes.map((n) => n + 1).join(", ")} memakai tampilan cadangan
              karena animasinya gagal dibuat tiga kali. Jalankan ulang untuk mencoba lagi.
            </p>
          )}
          <ThumbnailPanel ws={ws} id={id} view={view} busy={busy} onView={setView} />
          <dl className="facts">
            <dt>Bentuk</dt>
            <dd>{workspace?.aspect ?? "–"}</dd>
            <dt>{project.for_kids ? "Lagu" : "Suara"}</dt>
            <dd>
              {view.audio.length > 0
                ? `${view.audio.length} file, ${formatDuration(audioSecs)}`
                : "Belum ada"}
            </dd>
            <dt>Adegan</dt>
            <dd>{scenes.length > 0 ? scenes.length : "Belum ada"}</dd>
            {speakersOf(scenes).length > 0 && (
              <>
                <dt>Tokoh</dt>
                <dd>{speakersOf(scenes).join(", ")}</dd>
              </>
            )}
          </dl>
        </aside>
      </div>
      {confirmDialog}
    </>
  );
}
