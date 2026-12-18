import { convertFileSrc } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  errorText,
  IMPLEMENTED,
  STEPS,
  type JobProgress,
  type ProjectView,
  type Step,
  type Workspace,
} from "../api";
import type { Go, StartJob } from "../App";
import { CaptionEditor } from "../components/CaptionEditor";
import { CastPanel, speakersOf } from "../components/CastPanel";
import { LemoConfirm } from "../components/LemoConfirm";
import { StepCard } from "../components/StepCard";
import { Stepper } from "../components/Stepper";
import { UploadPanel } from "../components/UploadPanel";
import { formatDuration, initialStep, pipelineCells, previewFile, usedSteps } from "../lib/pipeline";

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

export function ProjectPage({ ws, id, job, tick, startJob }: Props) {
  const [view, setView] = useState<ProjectView | null>(null);
  const [workspace, setWorkspace] = useState<Workspace | null>(null);
  const [sel, setSel] = useState<Step | null>(null);
  const [prompt, setPrompt] = useState("");
  const [error, setError] = useState<string | null>(null);
  const promptLoadedFor = useRef<string | null>(null);
  const [chain, setChain] = useState(false);
  const [lemoStyle, setLemoStyle] = useState("");
  const [lemoNames, setLemoNames] = useState<Record<string, string>>({});
  const [confirmLemo, setConfirmLemo] = useState(false);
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
        setLemoStyle(found?.lemo_style ?? "");
      },
      () => undefined,
    );
  }, [ws]);

  const busy = job !== null;
  const isLemo = view?.video_engine === "lemo";
  const runningStep: Step | null = job && job.project === id ? job.step : null;

  // Follow the step that is running (also when "Jalankan semua" moves to the next one).
  useEffect(() => {
    if (runningStep) setSel(runningStep);
  }, [runningStep]);

  useEffect(() => {
    if (!isLemo) return;
    api.listLemoStyles().then(
      (list) => setLemoNames(Object.fromEntries(list.map((x) => [x.slug, x.name]))),
      () => undefined,
    );
  }, [isLemo]);

  // Steps "Jalankan semua" goes through. A Lemo video is slow and costs real credit, so it is
  // never chained: the queue stops before it (video still empty) or skips it (video exists).
  function autoSteps(v: ProjectView): Step[] {
    if (v.video_engine !== "lemo") return AUTO;
    // A Lemo film has no voice, so no audio and no combine step either.
    return v.project.steps.video.status !== "done" ? ["narration", "cast"] : ["narration", "cast", "caption"];
  }

  // "Jalankan semua": each time the project reloads after a step, start the next one that is
  // not done. A step that failed (or was cancelled) records its error, which ends the chain.
  useEffect(() => {
    if (!chain || !view || jobRef.current) return;
    const next = autoSteps(view).find((s) => view.project.steps[s].status !== "done");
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
    const next = autoSteps(view).find((s) => view.project.steps[s].status !== "done");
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

  async function run(step: Step, confirmed = false): Promise<boolean> {
    setError(null);
    if (step === "video" && isLemo && !confirmed) {
      setConfirmLemo(true);
      return false;
    }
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
  const current: Step = sel ?? initialStep(project, runningStep, isLemo);
  const preview = previewFile(project, { final: view.final_version, video: view.video_version }, isLemo);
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
        {autoSteps(view).some((s) => project.steps[s].status !== "done") &&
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

      <LemoConfirm
        open={confirmLemo}
        styleName={lemoNames[lemoStyle] ?? (lemoStyle || "belum dipilih")}
        lastRun={view.lemo_run}
        onCancel={() => setConfirmLemo(false)}
        onConfirm={() => {
          setConfirmLemo(false);
          void run("video", true);
        }}
      />

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      {autoSteps(view).some((s) => project.steps[s].status !== "done") && (
        <p className="muted chain-note">
          "Jalankan semua": narasi, aktor, sampai caption berurutan tanpa menunggu. Berhenti bila ada langkah
          gagal. Unggah tetap Anda tekan sendiri.
          {isLemo &&
            " Mesin Lemo tidak memakai suara, jadi langkah suara dan gabung dilewati. Video Lemo dijalankan sendiri (mahal dan lama); antrean berhenti sebelum video yang belum dibuat atau sudah usang."}
        </p>
      )}

      <Stepper
        cells={pipelineCells(project, runningStep, isLemo)}
        selected={current}
        onSelect={setSel}
      />

      <div className="project-grid">
        <div className="project-main">
        {STEPS.map((step, i) => {
          if (step !== current) return null;
          const state = project.steps[step];
          // Mirrors pipeline::can_run_for: combine may use a video that is out of date, and a
          // Lemo film (no voice) skips audio and combine.
          const used = usedSteps(isLemo);
          const before = used[used.indexOf(step) - 1];
          const skipped = !used.includes(step);
          const unlocked =
            !skipped &&
            (i === 0 ||
              (step === "combine"
                ? project.steps.video.status !== "empty" && project.steps.audio.status === "done"
                : project.steps[before].status === "done"));
          const running = job?.project === id && job.step === step;
          const copy = COPY[step];
          return (
            <StepCard
              key={step}
              title={copy.title}
              hint={
                step === "video" && isLemo
                  ? "Film Lemo tanpa suara: teks narasi tampil di layar, tiap adegan selama waktu membacanya. Hasilnya langsung menjadi video akhir."
                  : copy.hint
              }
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
              {skipped && (
                <p className="notice">
                  Tidak dipakai: mesin Lemo membuat video tanpa suara, jadi suara tidak dibuat dan
                  tidak digabung. Teks narasi tampil di layar.
                </p>
              )}
              {step === "cast" && view.scenes.length > 0 && (
                <CastPanel
                  ws={ws}
                  id={id}
                  view={view}
                  voiceless={isLemo}
                  busy={busy}
                  tick={tick}
                  onView={setView}
                />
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
              {step === "video" && !isLemo && view.scenes_before_lottie && (
                <p className="notice">Semua adegan akan ditulis ulang agar bisa memakai aset Lottie.</p>
              )}
              {step === "video" && isLemo && view.lemo_run && !view.lemo_run.ok && (
                <p className="step-error" role="alert">
                  Percobaan Lemo terakhir gagal setelah {Math.max(1, Math.round(view.lemo_run.seconds / 60))} mnt
                  {view.lemo_run.cost_known
                    ? ` dan biaya $${view.lemo_run.cost_usd.toFixed(2)}`
                    : ", biaya tidak diketahui (cek konsol Anthropic)"}
                  {view.lemo_run.error ? ": " + view.lemo_run.error : "."}
                </p>
              )}
              {step === "narration" && (
                <>
                  <label className="field">
                    <span>Prompt narasi</span>
                    <textarea
                      rows={4}
                      value={prompt}
                      disabled={running}
                      placeholder="Contoh: Jelaskan bagaimana tumbuhan membuat makanannya sendiri."
                      onChange={(e) => setPrompt(e.target.value)}
                    />
                  </label>
                  {scenes.length > 0 && (
                    <ol className="scenes" aria-label="Adegan">
                      {scenes.map((s, n) => (
                        <li key={n}>
                          <h4>{s.title || `Adegan ${n + 1}`}</h4>
                          {s.lines && s.lines.length > 0 ? (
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
          {!isLemo && preview === "video" && view.final_version !== null && (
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
          {!isLemo && project.lottie_note && <p className="notice">{project.lottie_note}</p>}
          {!isLemo && (project.scene_assets ?? []).some((ids) => ids.length > 0) && (
            <p className="muted">
              Aset Lottie per adegan:{" "}
              {(project.scene_assets ?? [])
                .map((ids, n) => `${n + 1}: ${ids.length}`)
                .join(", ")}
              . Rinciannya ada di Pustaka aset.
            </p>
          )}
          {project.fallback_scenes.length > 0 && (
            <p className="notice">
              Adegan {project.fallback_scenes.map((n) => n + 1).join(", ")} memakai tampilan cadangan
              karena animasinya gagal dibuat tiga kali. Jalankan ulang untuk mencoba lagi.
            </p>
          )}
          <dl className="facts">
            <dt>Mesin</dt>
            <dd>{isLemo ? "Lemo (sinematik)" : "Remotion (cepat)"}</dd>
            <dt>Bentuk</dt>
            <dd>{workspace?.aspect ?? "–"}</dd>
            <dt>Suara</dt>
            <dd>
              {isLemo
                ? "Tanpa suara"
                : view.audio.length > 0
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
    </>
  );
}
