import type { JobProgress } from "../api";
import type { Go, View } from "../App";
import { STEP_TITLES } from "../lib/pipeline";

export interface Crumb {
  label: string;
  view?: View;
}

export function Topbar({ crumbs, job, go }: { crumbs: Crumb[]; job: JobProgress | null; go: Go }) {
  return (
    <header className="topbar">
      <nav className="crumbs-bar" aria-label="Lokasi">
        {crumbs.map((c, i) => {
          const last = i === crumbs.length - 1;
          return (
            <span key={i} className={`crumb-seg${last ? " last" : ""}`}>
              {c.view && !last ? (
                <button className="crumb-link" onClick={() => go(c.view!)}>
                  {c.label}
                </button>
              ) : (
                <span className="ellipsis" title={c.label}>
                  {c.label}
                </span>
              )}
            </span>
          );
        })}
      </nav>
      {job && (
        <button
          className="job-chip"
          title="Buka project yang sedang berjalan"
          onClick={() => go({ page: "project", ws: job.workspace, project: job.project })}
        >
          <span className="ellipsis">
            {STEP_TITLES[job.step]}: {job.message}
          </span>
          <progress max={1} value={job.value} />
        </button>
      )}
    </header>
  );
}
