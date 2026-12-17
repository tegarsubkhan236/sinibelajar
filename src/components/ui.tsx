import type { Cell, Tone } from "../lib/pipeline";

export function StatCard({ label, value }: { label: string; value: string }) {
  return (
    <div className="card stat">
      <small>{label}</small>
      <div>{value}</div>
    </div>
  );
}

export function StatusPill({ tone, children }: { tone: Tone; children: string }) {
  return <span className={`pill pill-${tone}`}>{children}</span>;
}

const CELL_LABEL: Record<Cell, string> = {
  done: "selesai",
  run: "berjalan",
  stale: "perlu dibuat ulang",
  empty: "belum",
  skip: "tidak dipakai",
};

const CELL_NAMES = ["narasi", "suara", "video", "gabung", "caption", "unggah"];

/** Six small bars, one per pipeline step. */
export function PipelineDots({ cells }: { cells: Cell[] }) {
  return (
    <div
      className="dots"
      role="img"
      aria-label={cells.map((c, i) => `${CELL_NAMES[i]} ${CELL_LABEL[c]}`).join(", ")}
    >
      {cells.map((c, i) => (
        <i key={i} className={`dot-${c}`} />
      ))}
    </div>
  );
}
