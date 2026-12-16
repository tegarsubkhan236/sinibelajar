import type { ReactNode } from "react";
import type { Tone } from "../lib/pipeline";
import { StatusPill } from "./ui";

export type StepStatus = "empty" | "done" | "stale";

interface Props {
  title: string;
  hint: string;
  status: StepStatus;
  /** The step before this one is finished. */
  unlocked: boolean;
  /** The backend can run this step in this version. */
  available: boolean;
  /** Some job (this step or another) is running. */
  busy: boolean;
  running: boolean;
  progress?: { value: number; message: string } | null;
  error?: string | null;
  runLabel: string;
  rerunLabel: string;
  runDisabledReason?: string;
  onRun: () => void;
  onCancel: () => void;
  children?: ReactNode;
}

function statusLabel(p: Props): string {
  if (p.running) return "Berjalan";
  if (!p.unlocked) return "Menunggu langkah sebelumnya";
  if (p.status === "done") return "Selesai";
  if (p.status === "stale") return "Perlu dibuat ulang";
  return "Siap dijalankan";
}

function statusTone(p: Props): Tone {
  if (p.running) return "run";
  if (!p.unlocked) return "idle";
  if (p.status === "done") return "ok";
  if (p.status === "stale") return "warn";
  return "idle";
}

export function StepCard(p: Props) {
  const cls = p.running ? "running" : !p.unlocked ? "locked" : p.status;
  const canPress = p.unlocked && p.available && !p.busy && !p.runDisabledReason;
  return (
    <section className={`card panel step-${cls}`} aria-labelledby="step-title">
      <div className="step-body">
        <header className="step-head">
          <h3 id="step-title">{p.title}</h3>
          <StatusPill tone={statusTone(p)}>{statusLabel(p)}</StatusPill>
        </header>
        <p className="step-hint">{p.hint}</p>
        {p.children}
        {p.running && (
          <div className="progress" role="status">
            <progress max={1} value={p.progress?.value ?? 0} />
            <span>{p.progress?.message ?? "Memulai…"}</span>
          </div>
        )}
        {p.error && !p.running && (
          <p className="step-error" role="alert">
            {p.error}
          </p>
        )}
        <div className="step-actions">
          {p.running ? (
            <button type="button" className="btn" onClick={p.onCancel}>
              Batal
            </button>
          ) : p.available ? (
            <button
              type="button"
              className={p.status === "empty" ? "btn btn-primary" : "btn"}
              disabled={!canPress}
              title={p.runDisabledReason}
              onClick={p.onRun}
            >
              {p.status === "empty" ? p.runLabel : p.rerunLabel}
            </button>
          ) : (
            <span className="muted">Belum tersedia di versi ini</span>
          )}
        </div>
      </div>
    </section>
  );
}
