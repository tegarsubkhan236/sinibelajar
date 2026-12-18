import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorText, type Voice } from "../api";

const LANGUAGES = [
  { value: "id", label: "Indonesia" },
  { value: "en", label: "Inggris" },
  { value: "", label: "Semua bahasa" },
];

interface Props {
  /** The voice currently set in the workspace form. */
  selected: string;
  onPick: (voice: Voice) => void;
  /** Replaces the default explanation, for example when picking the voice of one actor. */
  lead?: string;
}

/** Browses the public Fish Audio voice library; each voice has a sample to listen to. */
export function VoicePicker({ selected, onPick, lead }: Props) {
  const [query, setQuery] = useState("");
  const [language, setLanguage] = useState("id");
  /** What the visible list was fetched with; the pager uses this, not the live input text. */
  const [submitted, setSubmitted] = useState({ query: "", language: "id" });
  const [voices, setVoices] = useState<Voice[]>([]);
  const [page, setPage] = useState(1);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [searched, setSearched] = useState(false);
  const listRef = useRef<HTMLUListElement>(null);
  /** Ignores answers that arrive after a newer search was started. */
  const latest = useRef(0);

  const load = useCallback(async (q: string, lang: string, next: number) => {
    setSubmitted({ query: q, language: lang });
    listRef.current?.querySelectorAll("audio").forEach((a) => a.pause());
    const ticket = ++latest.current;
    setLoading(true);
    setError(null);
    try {
      const result = await api.listVoices(q, lang, next);
      if (ticket !== latest.current) return;
      setVoices(result.voices);
      setHasMore(result.has_more);
      setPage(next);
      setSearched(true);
    } catch (e) {
      if (ticket === latest.current) setError(errorText(e));
    } finally {
      if (ticket === latest.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load("", "id", 1);
  }, [load]);

  /** Only one sample plays at a time. */
  const onlyThisPlays = (e: React.SyntheticEvent<HTMLAudioElement>) => {
    listRef.current?.querySelectorAll("audio").forEach((a) => {
      if (a !== e.currentTarget) a.pause();
    });
  };

  return (
    <section className="voices" aria-label="Pilih suara">
      <h3>Pilih suara</h3>
      <p className="lead">
        {lead ??
          "Suara dari pustaka komunitas Fish Audio. Dengarkan contohnya, lalu pilih satu supaya semua adegan memakai suara yang sama."}{" "}
        Pastikan Anda berhak memakai suara yang dipilih.
      </p>
      <div className="voice-search">
        <input
          aria-label="Cari nama suara"
          placeholder="Cari nama suara"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              void load(query, language, 1);
            }
          }}
        />
        <select
          aria-label="Bahasa suara"
          value={language}
          onChange={(e) => {
            setLanguage(e.target.value);
            void load(query, e.target.value, 1);
          }}
        >
          {LANGUAGES.map((l) => (
            <option key={l.value} value={l.value}>
              {l.label}
            </option>
          ))}
        </select>
        <button className="btn" type="button" disabled={loading} onClick={() => void load(query, language, 1)}>
          Cari
        </button>
      </div>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
      {searched && !error && voices.length === 0 && <p className="muted">Tidak ada suara yang cocok.</p>}

      <ul className="voice-list" ref={listRef}>
        {voices.map((v) => {
          const chosen = v.id === selected;
          return (
            <li key={v.id} className={chosen ? "voice voice-chosen" : "voice"}>
              <div className="voice-info">
                <strong>{v.title}</strong>
                {v.description && <span className="voice-desc">{v.description}</span>}
                {v.tags.length > 0 && <small>{v.tags.slice(0, 5).join(", ")}</small>}
              </div>
              {v.sample_url ? (
                <audio controls preload="none" src={v.sample_url} onPlay={onlyThisPlays} />
              ) : (
                <span className="muted">Tanpa contoh suara</span>
              )}
              <button
                type="button"
                className={chosen ? "btn" : "btn btn-primary"}
                disabled={chosen}
                onClick={() => onPick(v)}
              >
                {chosen ? "Dipakai" : "Pakai suara ini"}
              </button>
            </li>
          );
        })}
      </ul>
      <nav className="voice-pager" aria-label="Halaman suara">
        <button
          type="button"
          className="btn"
          disabled={page === 1 || loading}
          onClick={() => void load(submitted.query, submitted.language, page - 1)}
        >
          Sebelumnya
        </button>
        <span>Halaman {page}</span>
        <button
          type="button"
          className="btn"
          disabled={!hasMore || loading}
          onClick={() => void load(submitted.query, submitted.language, page + 1)}
        >
          Berikutnya
        </button>
      </nav>
      {loading && voices.length === 0 && <p className="muted">Memuat daftar suara…</p>}
    </section>
  );
}
