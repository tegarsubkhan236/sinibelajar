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
} from "../api";
import type { Go, StartJob } from "../App";
import { CaptionEditor } from "../components/CaptionEditor";
import { StepCard } from "../components/StepCard";
import { UploadPanel } from "../components/UploadPanel";

const COPY: Record<Step, { title: string; hint: string; run: string; rerun: string }> = {
  narration: {
    title: "Narasi",
    hint: "Tulis prompt, lalu AI menyusun adegan dan teks yang akan dibacakan.",
    run: "Buat narasi",
    rerun: "Buat ulang narasi",
  },
  audio: {
    title: "Suara",
    hint: "Setiap adegan dibacakan oleh Fish Audio.",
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
const AUTO: Step[] = ["narration", "audio", "video", "combine", "caption"];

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
  const [wsName, setWsName] = useState("Workspace");
  const [prompt, setPrompt] = useState("");
  const [error, setError] = useState<string | null>(null);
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
      (all) => setWsName(all.find((w) => w.id === ws)?.name ?? "Workspace"),
      () => undefined,
    );
  }, [ws]);

  const busy = job !== null;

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
  const poster =
    view.thumbnail_version !== null
      ? `${convertFileSrc(`${view.dir}/thumbnail.jpg`)}?v=${view.thumbnail_version}`
      : undefined;

  return (
    <>
      <nav className="crumbs" aria-label="Lokasi">
        <button className="crumb" onClick={() => go({ page: "library" })}>
          Semua workspace
        </button>
        <button className="crumb" onClick={() => go({ page: "workspace", ws })}>
          {wsName}
        </button>
      </nav>
      <h1>{project.name}</h1>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      {AUTO.some((s) => project.steps[s].status !== "done") && (
        <div className="chain">
          {chain ? (
            <button type="button" className="btn" onClick={stopChain}>
              Hentikan antrean
            </button>
          ) : (
            <button type="button" className="btn btn-primary" disabled={busy} onClick={startChain}>
              Jalankan semua
            </button>
          )}
          <small className="muted">
            Narasi sampai caption berurutan tanpa menunggu. Berhenti bila ada langkah gagal. Unggah
            tetap Anda tekan sendiri.
          </small>
        </div>
      )}

      <div className="sheet">
        {STEPS.map((step, i) => {
          const state = project.steps[step];
          // Mirrors pipeline::can_run: combine may use a video that is out of date.
          const unlocked =
            i === 0 ||
            (step === "combine"
              ? project.steps.video.status !== "empty" && project.steps.audio.status === "done"
              : project.steps[STEPS[i - 1]].status === "done");
          const running = job?.project === id && job.step === step;
          const copy = COPY[step];
          return (
            <StepCard
              key={step}
              index={i + 1}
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
                    await api.saveCaption(ws, id, file);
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
                    await api.saveUploadOptions(ws, id, options);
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
              {step === "combine" && view.final_version !== null && (
                <>
                  <video
                    key={view.final_version}
                    className="player"
                    poster={poster}
                    controls
                    preload="metadata"
                    src={`${convertFileSrc(`${view.dir}/final.mp4`)}?v=${view.final_version}`}
                  />
                  <button
                    type="button"
                    className="btn btn-quiet"
                    onClick={() =>
                      void revealItemInDir(`${view.dir}\\final.mp4`).catch((e) =>
                        setError(errorText(e)),
                      )
                    }
                  >
                    Buka folder
                  </button>
                </>
              )}
              {step === "video" && view.video_version !== null && (
                <>
                  <video
                    key={view.video_version}
                    className="player"
                    poster={poster}
                    controls
                    preload="metadata"
                    src={`${convertFileSrc(`${view.dir}/video.mp4`)}?v=${view.video_version}`}
                  />
                  {project.fallback_scenes.length > 0 && (
                    <p className="notice">
                      Adegan{" "}
                      {project.fallback_scenes.map((n) => n + 1).join(", ")} memakai
                      tampilan cadangan karena animasinya gagal dibuat tiga kali.
                      Jalankan ulang untuk mencoba lagi.
                    </p>
                  )}
                </>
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
                          <p>{s.narration}</p>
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
    </>
  );
}
