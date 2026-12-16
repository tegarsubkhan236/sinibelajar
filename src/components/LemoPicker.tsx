import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { api, errorText, type LemoStyle } from "../api";
import { PAGE_SIZE, clampPage, pageCount, pageOfIndex, pageSlice } from "../lib/paging";

// Demo films and stills of the Lemo gallery (public, CORS open, range requests). The film is only
// downloaded when the user presses play.
const FILM = (slug: string) => `https://lemomo-ai.github.io/lemo-opuscar-films/${slug}.mp4`;
const STILL = (slug: string) =>
  `https://lemomo-ai.github.io/lemo-opuscar/media/films/${slug}/still-0-640.webp`;

/** Film styles of the Lemo library, five per page, each with a demo film that plays in place. */
export function LemoPicker({ selected, onPick }: { selected: string; onPick: (slug: string) => void }) {
  const [styles, setStyles] = useState<LemoStyle[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [page, setPage] = useState<number | null>(null);
  const [broken, setBroken] = useState<Set<string>>(new Set());
  const radios = useRef<Map<string, HTMLButtonElement>>(new Map());
  const list = useRef<HTMLDivElement | null>(null);
  const focusSlug = useRef<string | null>(null);

  useEffect(() => {
    api
      .listLemoStyles()
      .then(setStyles)
      .catch((e) => setError(errorText(e)));
  }, []);

  // After a page change by keyboard, focus the style that was moved to.
  useEffect(() => {
    if (focusSlug.current) {
      radios.current.get(focusSlug.current)?.focus();
      focusSlug.current = null;
    }
  }, [page]);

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
  const pages = pageCount(all.length);
  // Start on the page of the chosen style.
  const shown = clampPage(
    page ?? pageOfIndex(all.findIndex((s) => s.slug === current)),
    all.length,
  );
  const visible = pageSlice(all, shown);
  // One stop in the tab order: the chosen style when it is on this page, else the first one.
  const tabSlug = visible.some((s) => s.slug === current) ? current : visible[0].slug;

  function move(from: number, delta: number) {
    const to = (from + delta + all.length) % all.length;
    focusSlug.current = all[to].slug;
    setPage(pageOfIndex(to));
    onPick(all[to].slug);
    // Same page: the effect above does not run, so focus right away.
    radios.current.get(all[to].slug)?.focus();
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

  // One film at a time.
  function onPlay(target: HTMLVideoElement) {
    list.current?.querySelectorAll("video").forEach((v) => {
      if (v !== target) v.pause();
    });
  }

  return (
    <div className="styles">
      <h3 id="lemo-style-label">Gaya film (Lemo)</h3>
      <p className="muted">Putar contoh film tiap gaya di sini, lalu pilih yang cocok.</p>
      <div role="radiogroup" aria-labelledby="lemo-style-label" className="lemo-list" ref={list}>
        {visible.map((s) => {
          const i = all.indexOf(s);
          const on = s.slug === current;
          return (
            <div key={s.slug} className={`lemo-row${on ? " style-card-on" : ""}`}>
              <div className="lemo-media">
                {broken.has(s.slug) ? (
                  <div className="lemo-broken">Contoh tidak bisa dimuat. Periksa internet Anda.</div>
                ) : (
                  <video
                    controls
                    preload="none"
                    poster={STILL(s.slug)}
                    src={FILM(s.slug)}
                    aria-label={`Contoh film gaya ${s.name}`}
                    onPlay={(e) => onPlay(e.currentTarget)}
                    onError={() => setBroken((b) => new Set(b).add(s.slug))}
                  />
                )}
              </div>
              <button
                type="button"
                role="radio"
                aria-checked={on}
                tabIndex={s.slug === tabSlug ? 0 : -1}
                ref={(el) => {
                  if (el) radios.current.set(s.slug, el);
                  else radios.current.delete(s.slug);
                }}
                className="lemo-pick"
                onClick={() => onPick(s.slug)}
                onKeyDown={(e) => onKey(i, e)}
              >
                <span className="style-name">
                  {s.name}
                  {on && <span className="style-mark"> (dipilih)</span>}
                </span>
                <small className="muted">{s.category}</small>
              </button>
            </div>
          );
        })}
      </div>
      <div className="lemo-pager">
        <button
          type="button"
          className="btn btn-quiet"
          disabled={shown === 0}
          onClick={() => setPage(shown - 1)}
        >
          Sebelumnya
        </button>
        <span className="muted" role="status">
          Halaman {shown + 1} dari {pages} ({all.length} gaya, {PAGE_SIZE} per halaman)
        </span>
        <button
          type="button"
          className="btn btn-quiet"
          disabled={shown >= pages - 1}
          onClick={() => setPage(shown + 1)}
        >
          Berikutnya
        </button>
      </div>
    </div>
  );
}
