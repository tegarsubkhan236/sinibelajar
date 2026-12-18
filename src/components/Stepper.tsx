import type { Step } from "../api";
import { STEP_TITLES, type Cell } from "../lib/pipeline";

const ORDER: Step[] = ["narration", "cast", "audio", "video", "combine", "caption", "upload"];

/** The steps in a row; the selected one is shown in the panel below it. */
export function Stepper({
  cells,
  selected,
  onSelect,
}: {
  cells: Cell[];
  selected: Step;
  onSelect: (s: Step) => void;
}) {
  return (
    <nav className="card stepper" aria-label="Langkah">
      {ORDER.map((step, i) => {
        const cell = cells[i];
        return (
          <button
            key={step}
            type="button"
            className={`stepper-item cell-${cell}${step === selected ? " selected" : ""}`}
            aria-current={step === selected ? "step" : undefined}
            onClick={() => onSelect(step)}
          >
            <span className="stepper-dot" aria-hidden="true">
              {cell === "done" ? "✓" : i + 1}
            </span>
            <span className="stepper-title">{STEP_TITLES[step]}</span>
          </button>
        );
      })}
    </nav>
  );
}
