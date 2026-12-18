// Pure helpers for the dashboard. Only `import type` from ../api: node --test loads this file
// directly, and a value import would pull in Tauri.
import type { ChannelRow, Project, Step } from "../api";

/** `skip`: a step the project does not use (audio and combine in a voiceless Lemo film). */
export type Cell = "done" | "run" | "stale" | "empty" | "skip";
export type Tone = "run" | "fail" | "warn" | "ok" | "idle" | "done";
export interface ProjectStatus {
  label: string;
  tone: Tone;
  rank: number;
}

const ORDER: Step[] = ["narration", "cast", "audio", "video", "combine", "caption", "upload"];

/** The steps a project goes through. A Lemo film has no voice: no audio and no combine step. */
export function usedSteps(voiceless = false): Step[] {
  return voiceless ? ORDER.filter((s) => s !== "audio" && s !== "combine") : ORDER;
}

export function stepsDone(p: Project, voiceless = false): number {
  return usedSteps(voiceless).filter((s) => p.steps[s].status === "done").length;
}

export function pipelineCells(p: Project, running: Step | null, voiceless = false): Cell[] {
  const used = usedSteps(voiceless);
  return ORDER.map((s) => {
    if (running === s) return "run";
    if (!used.includes(s)) return "skip";
    const status = p.steps[s].status;
    return status === "done" ? "done" : status === "stale" ? "stale" : "empty";
  });
}

export function projectStatus(p: Project, running: Step | null, voiceless = false): ProjectStatus {
  const used = usedSteps(voiceless);
  if (running !== null) return { label: "Berjalan", tone: "run", rank: 0 };
  if (used.some((s) => p.steps[s].error)) return { label: "Gagal", tone: "fail", rank: 1 };
  if (used.some((s) => p.steps[s].status === "stale")) {
    return { label: "Perlu dibuat ulang", tone: "warn", rank: 2 };
  }
  if (p.steps.upload.status === "done") return { label: "Terunggah", tone: "done", rank: 5 };
  if (p.steps.caption.status === "done") return { label: "Siap diunggah", tone: "ok", rank: 3 };
  return { label: "Belum selesai", tone: "idle", rank: 4 };
}

export function sortByAttention<
  T extends { project: Project; running: Step | null; name: string; ws?: { video_engine?: string } },
>(rows: T[]): T[] {
  const rank = (r: T) => projectStatus(r.project, r.running, r.ws?.video_engine === "lemo").rank;
  return [...rows].sort(
    (a, b) =>
      rank(a) - rank(b) ||
      a.name.toLowerCase().localeCompare(b.name.toLowerCase()),
  );
}

export function channelTotals(rows: ChannelRow[]): { uploaded: number; views: number | null } {
  const measured = rows.filter((r) => r.stats);
  return {
    uploaded: rows.filter((r) => !r.missing).length,
    views: measured.length === 0 ? null : measured.reduce((n, r) => n + r.stats!.views, 0),
  };
}

export function initialStep(p: Project, running: Step | null, voiceless = false): Step {
  if (running !== null) return running;
  return usedSteps(voiceless).find((s) => p.steps[s].status !== "done") ?? "upload";
}

export const STEP_TITLES: Record<Step, string> = {
  narration: "Narasi",
  cast: "Aktor",
  audio: "Suara",
  video: "Video",
  combine: "Gabung",
  caption: "Caption",
  upload: "Unggah",
};

/**
 * Which mp4 the preview plays. The combined video only counts while the combine step is done:
 * after the video is made again `final.mp4` is the old cut. A voiceless film's video step
 * writes `final.mp4` itself, so there it counts while the video step is done.
 */
export function previewFile(
  p: Project,
  versions: { final: number | null; video: number | null },
  voiceless = false,
): "final" | "video" | null {
  if (voiceless && p.steps.video.status === "done" && versions.final !== null) return "final";
  if (p.steps.combine.status === "done" && versions.final !== null) return "final";
  if (versions.video !== null) return "video";
  return versions.final !== null ? "final" : null;
}

/** m:ss, rounding the whole length first so 119.6 s reads 2:00, never 1:60. */
export function formatDuration(secs: number): string {
  const t = Math.round(secs);
  return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`;
}
