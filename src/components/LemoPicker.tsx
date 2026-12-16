import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { api, errorText, type LemoStyle } from "../api";

const GALLERY = "https://lemomo-ai.github.io/lemo-opuscar/";

/** Film styles of the Lemo library, grouped by category. Radio-group like StylePicker. */
export function LemoPicker({ selected, onPick }: { selected: string; onPick: (slug: string) => void }) {
  const [styles, setStyles] = useState<LemoStyle[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const refs = useRef<(HTMLButtonElement | null)[]>([]);

  useEffect(() => {
    api
      .listLemoStyles()
      .then(setStyles)
      .catch((e) => setError(errorText(e)));
  }, []);

  if (error) {
    return (
      <p className="step-error" role="alert">
        {error}
      </p>
    );
  }
  if (!styles) return <p className="muted">Memuat gaya film...</p>;
  if (styles.length === 0) return <p className="muted">Belum ada gaya film di Lemo.</p>;

  const all = styles;
  const current = all.some((s) => s.slug === selected) ? selected : "";
  // One stop in the tab order: the chosen style, or the first when none is chosen.
  const focusIndex = Math.max(
    0,
    all.findIndex((s) => s.slug === current),
  );

  function move(from: number, delta: number) {
    const to = (from + delta + all.length) % all.length;
    refs.current[to]?.focus();
    onPick(all[to].slug);
  }

  function onKey(i: number, e: KeyboardEvent<HTMLButtonElement>) {
    const steps: Record<string, number> = {
      ArrowRight: 1,
      ArrowDown: 1,
      ArrowLeft: -1,
      ArrowUp: -1,
      Home: -i,
      End: all.length - 1 - i,
    };
    if (e.key in steps) {
      e.preventDefault();
      move(i, steps[e.key]);
    }
  }

  const categories = [...new Set(all.map((s) => s.category))];

  return (
    <div className="styles">
      <h3 id="lemo-style-label">Gaya film (Lemo)</h3>
      <p className="muted">
        Gaya dari pustaka Lemo.{" "}
        <button type="button" className="link" onClick={() => void openUrl(GALLERY)}>
          Lihat contoh
        </button>
      </p>
      <div role="radiogroup" aria-labelledby="lemo-style-label">
        {categories.map((cat) => (
          <section key={cat} className="lemo-cat" aria-label={cat}>
            <h4>{cat}</h4>
            <div className="lemo-grid">
              {all.map((s, i) =>
                s.category !== cat ? null : (
                  <button
                    key={s.slug}
                    type="button"
                    role="radio"
                    aria-checked={s.slug === current}
                    tabIndex={i === focusIndex ? 0 : -1}
                    ref={(el) => {
                      refs.current[i] = el;
                    }}
                    className={`lemo-card${s.slug === current ? " style-card-on" : ""}`}
                    onClick={() => onPick(s.slug)}
                    onKeyDown={(e) => onKey(i, e)}
                  >
                    <span className="style-name">
                      {s.name}
                      {s.slug === current && <span className="style-mark"> (dipilih)</span>}
                    </span>
                    {s.name_zh && <small className="muted">{s.name_zh}</small>}
                  </button>
                ),
              )}
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
