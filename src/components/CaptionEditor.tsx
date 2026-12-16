import { useEffect, useRef, useState } from "react";
import { CAPTION_LIMITS, type CaptionFile, type CaptionOption } from "../api";

interface Props {
  caption: CaptionFile;
  /** Called with the edited file when a field loses focus or another style is picked. */
  onSave: (file: CaptionFile) => Promise<void>;
}

const length = (text: string) => [...text].length;

function Counter({ value, max }: { value: number; max: number }) {
  return (
    <span className={value > max ? "counter over" : "counter"}>
      {value} / {max}
    </span>
  );
}

/** Descriptions end with the hashtags, the way they are pasted into YouTube. */
const withTags = (o: CaptionOption) =>
  o.hashtags.length > 0 ? `${o.description}\n\n${o.hashtags.join(" ")}` : o.description;

/** Three caption styles to compare; edits are saved as they are made. */
export function CaptionEditor({ caption, onSave }: Props) {
  const [file, setFile] = useState(caption);
  const [tags, setTags] = useState("");
  const [copied, setCopied] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => setFile(caption), [caption]);

  const index = Math.min(file.chosen, file.options.length - 1);
  const option = file.options[index];

  useEffect(() => setTags(option.hashtags.join(" ")), [option.hashtags]);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const save = async (next: CaptionFile) => {
    setError(null);
    try {
      await onSave(next);
    } catch (e) {
      setError(String(e));
    }
  };

  const edit = (patch: Partial<CaptionOption>) =>
    setFile((f) => ({
      ...f,
      options: f.options.map((o, i) => (i === index ? { ...o, ...patch } : o)),
    }));

  const copy = async (label: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(label);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setCopied(null), 1800);
    } catch {
      setError("Tidak bisa menyalin ke clipboard.");
    }
  };

  const commitTags = () => {
    const list = tags
      .split(/[\s,]+/)
      .filter(Boolean)
      .map((t) => (t.startsWith("#") ? t : `#${t}`));
    const next = {
      ...file,
      options: file.options.map((o, i) => (i === index ? { ...o, hashtags: list } : o)),
    };
    setFile(next);
    void save(next);
  };

  const tagCount = tags.split(/[\s,]+/).filter(Boolean).length;

  return (
    <div className="caption">
      <div className="tabs" role="tablist" aria-label="Gaya caption">
        {file.options.map((o, i) => (
          <button
            key={i}
            type="button"
            role="tab"
            aria-selected={i === index}
            className={i === index ? "tab on" : "tab"}
            onClick={() => {
              const next = { ...file, chosen: i };
              setFile(next);
              void save(next);
            }}
          >
            {o.style || `Gaya ${i + 1}`}
          </button>
        ))}
      </div>

      <label className="field">
        <span className="field-top">
          Judul <Counter value={length(option.title)} max={CAPTION_LIMITS.title} />
        </span>
        <input
          value={option.title}
          onChange={(e) => edit({ title: e.target.value })}
          onBlur={() => void save(file)}
        />
      </label>
      <label className="field">
        <span className="field-top">Hook untuk 3 detik pertama</span>
        <input
          value={option.hook}
          onChange={(e) => edit({ hook: e.target.value })}
          onBlur={() => void save(file)}
        />
      </label>
      <label className="field">
        <span className="field-top">
          Deskripsi <Counter value={length(option.description)} max={CAPTION_LIMITS.description} />
        </span>
        <textarea
          rows={6}
          value={option.description}
          onChange={(e) => edit({ description: e.target.value })}
          onBlur={() => void save(file)}
        />
      </label>
      <label className="field">
        <span className="field-top">
          Hashtag{" "}
          <span className={tagCount > CAPTION_LIMITS.hashtags ? "counter over" : "counter"}>
            {tagCount} dari maks. {CAPTION_LIMITS.hashtags}
          </span>
        </span>
        <input
          value={tags}
          placeholder="#fotosintesis #IPA"
          onChange={(e) => setTags(e.target.value)}
          onBlur={commitTags}
        />
      </label>

      <div className="caption-actions">
        <button type="button" className="btn" onClick={() => void copy("judul", option.title)}>
          Salin judul
        </button>
        <button type="button" className="btn" onClick={() => void copy("deskripsi", withTags(option))}>
          Salin deskripsi
        </button>
        <button
          type="button"
          className="btn"
          onClick={() => void copy("semua", `${option.title}\n\n${withTags(option)}`)}
        >
          Salin semua
        </button>
        {copied && (
          <span className="muted" role="status">
            {copied === "semua" ? "Semua tersalin" : `Salinan ${copied} siap ditempel`}
          </span>
        )}
      </div>
      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
