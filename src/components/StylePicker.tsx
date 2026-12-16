import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { api, errorText, type StyleInfo } from "../api";

const CUSTOM = "custom";

const reducedMotion = () =>
  typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

function StyleCard({
  style,
  checked,
  focusable,
  onPick,
  onKey,
  buttonRef,
}: {
  style: { id: string; name: string; summary: string };
  checked: boolean;
  focusable: boolean;
  onPick: () => void;
  onKey: (e: KeyboardEvent<HTMLButtonElement>) => void;
  buttonRef: (el: HTMLButtonElement | null) => void;
}) {
  const video = useRef<HTMLVideoElement>(null);
  const [active, setActive] = useState(false);
  const hasVideo = style.id !== CUSTOM;

  const wantPlay = (active || checked) && !reducedMotion();
  useEffect(() => {
    const v = video.current;
    if (!v) return;
    if (wantPlay) {
      void v.play().catch(() => {});
    } else {
      v.pause();
    }
  }, [wantPlay]);

  return (
    <button
      type="button"
      role="radio"
      aria-checked={checked}
      tabIndex={focusable ? 0 : -1}
      ref={buttonRef}
      className={`style-card${checked ? " style-card-on" : ""}`}
      onClick={onPick}
      onKeyDown={onKey}
      onMouseEnter={() => setActive(true)}
      onMouseLeave={() => setActive(false)}
      onFocus={() => setActive(true)}
      onBlur={() => setActive(false)}
    >
      <span className="style-thumb" aria-hidden="true">
        {hasVideo ? (
          <video
            ref={video}
            src={`/styles/${style.id}.mp4#t=1`}
            muted
            loop
            playsInline
            preload="metadata"
          />
        ) : (
          <span className="style-thumb-custom">Aturan sendiri</span>
        )}
      </span>
      <span className="style-name">
        {style.name}
        {checked && <span className="style-mark"> (dipilih)</span>}
      </span>
      <span className="style-summary">{style.summary}</span>
    </button>
  );
}

export function StylePicker({ selected, onPick }: { selected: string; onPick: (id: string) => void }) {
  const [styles, setStyles] = useState<StyleInfo[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const refs = useRef<(HTMLButtonElement | null)[]>([]);

  useEffect(() => {
    api
      .listStyles()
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
  if (!styles) return <p className="muted">Memuat gaya animasi...</p>;

  const items = [
    ...styles,
    {
      id: CUSTOM,
      name: "Gaya sendiri",
      summary: "Tanpa gaya bawaan; hanya aturan visual yang Anda tulis.",
    },
  ];
  // An id that is not in the catalogue behaves as custom.
  const current = items.some((s) => s.id === selected) ? selected : CUSTOM;

  function move(from: number, delta: number) {
    const to = (from + delta + items.length) % items.length;
    refs.current[to]?.focus();
    onPick(items[to].id);
  }

  function onKey(i: number, e: KeyboardEvent<HTMLButtonElement>) {
    if (e.key === "ArrowRight" || e.key === "ArrowDown") {
      e.preventDefault();
      move(i, 1);
    } else if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
      e.preventDefault();
      move(i, -1);
    } else if (e.key === "Home") {
      e.preventDefault();
      move(i, -i);
    } else if (e.key === "End") {
      e.preventDefault();
      move(i, items.length - 1 - i);
    }
  }

  return (
    <div className="styles">
      <h3 id="style-label">Gaya animasi</h3>
      <div className="style-grid" role="radiogroup" aria-labelledby="style-label">
        {items.map((s, i) => (
          <StyleCard
            key={s.id}
            style={s}
            checked={s.id === current}
            focusable={s.id === current}
            onPick={() => onPick(s.id)}
            onKey={(e) => onKey(i, e)}
            buttonRef={(el) => {
              refs.current[i] = el;
            }}
          />
        ))}
      </div>
    </div>
  );
}
