import { useEffect, useState } from "react";
import {
  api,
  LICENCE_LABELS,
  type LottieAsset,
  type LottieHit,
  type LottieLicence,
  type NewLottieAsset,
} from "../api";
import { LottiePreview } from "../components/LottiePreview";

function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : "Terjadi kesalahan";
}

const EMPTY_META: NewLottieAsset = {
  title: "",
  description: "",
  tags: [],
  loops: true,
  licence: "own",
  licence_note: "",
  author: "",
  source_url: "",
};

/** The Lottie asset library: search LottieFiles, keep animations, import files. */
export function AssetsPage() {
  const [tab, setTab] = useState<"search" | "library">("library");
  const [assets, setAssets] = useState<LottieAsset[]>([]);
  const [connected, setConnected] = useState<boolean | null>(null);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<LottieHit[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [importText, setImportText] = useState<string | null>(null);
  const [meta, setMeta] = useState<NewLottieAsset>(EMPTY_META);

  const reload = () => api.listLottieAssets().then(setAssets, (e) => setError(errorText(e)));
  useEffect(() => {
    void reload();
    api.lottiefilesStatus().then((s) => setConnected(s.connected), () => setConnected(false));
  }, []);

  async function run(label: string, work: () => Promise<void>) {
    setBusy(label);
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  async function pickFile(file: File | undefined) {
    if (!file) return;
    const text = await file.text();
    setImportText(text);
    setMeta({ ...EMPTY_META, title: file.name.replace(/\.json$/i, "") });
  }

  return (
    <div className="assets-page">
      <div className="page-head">
        <h1>Pustaka aset</h1>
      </div>
      <p className="muted">
        Animasi Lottie yang dipakai Remotion. Saat membuat video, aplikasi memilih dari sini dan,
        jika LottieFiles terhubung, mencari animasi baru sendiri.
      </p>

      <div className="tabs" role="tablist" aria-label="Pustaka aset">
        <button role="tab" aria-selected={tab === "library"} className={`tab${tab === "library" ? " on" : ""}`} onClick={() => setTab("library")}>
          Pustaka ({assets.length})
        </button>
        <button role="tab" aria-selected={tab === "search"} className={`tab${tab === "search" ? " on" : ""}`} onClick={() => setTab("search")}>
          Cari di LottieFiles
        </button>
      </div>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      {tab === "search" && (
        <section className="card panel">
          {connected === false && (
            <p className="notice">LottieFiles belum terhubung. Hubungkan di Pengaturan untuk mencari.</p>
          )}
          <form
            className="asset-search"
            onSubmit={(e) => {
              e.preventDefault();
              void run("search", async () => setHits(await api.searchLottie(query)));
            }}
          >
            <input
              aria-label="Kata pencarian"
              placeholder="Contoh: plant, sun, rocket (bahasa Inggris lebih banyak hasil)"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <button className="btn btn-primary" disabled={busy !== null || !query.trim() || !connected}>
              {busy === "search" ? "Mencari…" : "Cari"}
            </button>
          </form>
          {hits && hits.length === 0 && <p className="muted">Tidak ada hasil.</p>}
          {hits && hits.length > 0 && (
            <ul className="asset-grid">
              {hits.map((h) => (
                <li key={h.source_id} className="asset-card">
                  <strong className="ellipsis" title={h.name}>{h.name}</strong>
                  {h.author && <small className="muted">oleh {h.author}</small>}
                  {h.in_library ? (
                    <span className="muted">Sudah di pustaka</span>
                  ) : (
                    <button
                      className="btn"
                      disabled={busy !== null}
                      onClick={() =>
                        void run(`add-${h.source_id}`, async () => {
                          const a = await api.addLottieFromSearch(h);
                          setHits((list) => list?.map((x) => (x.source_id === h.source_id ? { ...x, in_library: a.id } : x)) ?? null);
                          await reload();
                        })
                      }
                    >
                      {busy === `add-${h.source_id}` ? "Menyimpan…" : "Simpan ke pustaka"}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <p className="muted">Animasi gratis LottieFiles memakai Lottie Simple License: boleh untuk video komersial.</p>
        </section>
      )}

      {tab === "library" && (
        <section className="card panel">
          <label className="btn asset-import">
            Impor file Lottie (.json)
            <input type="file" accept=".json,application/json" hidden onChange={(e) => void pickFile(e.target.files?.[0])} />
          </label>

          {importText !== null && (
            <div className="asset-import-form">
              <LottiePreview json={importText} />
              <label className="field">
                <span>Judul</span>
                <input value={meta.title} onChange={(e) => setMeta({ ...meta, title: e.target.value })} />
              </label>
              <label className="field">
                <span>Kata kunci (pisahkan dengan koma)</span>
                <input
                  value={meta.tags.join(", ")}
                  onChange={(e) => setMeta({ ...meta, tags: e.target.value.split(",").map((t) => t.trim()) })}
                />
              </label>
              <label className="field">
                <span>Lisensi</span>
                <select value={meta.licence} onChange={(e) => setMeta({ ...meta, licence: e.target.value as LottieLicence })}>
                  {Object.entries(LICENCE_LABELS).map(([k, v]) => (
                    <option key={k} value={k}>
                      {v}
                    </option>
                  ))}
                </select>
              </label>
              {(meta.licence === "cc-by" || meta.licence === "other") && (
                <label className="field">
                  <span>Keterangan lisensi</span>
                  <input
                    placeholder="Contoh: nama pembuat untuk CC BY"
                    value={meta.licence_note}
                    onChange={(e) => setMeta({ ...meta, licence_note: e.target.value })}
                  />
                </label>
              )}
              <div className="caption-actions">
                <button
                  className="btn btn-primary"
                  disabled={busy !== null}
                  onClick={() =>
                    void run("import", async () => {
                      await api.importLottieAsset(importText, meta);
                      setImportText(null);
                      await reload();
                    })
                  }
                >
                  Simpan
                </button>
                <button className="btn" onClick={() => setImportText(null)}>
                  Batal
                </button>
              </div>
            </div>
          )}

          {assets.length === 0 ? (
            <p className="muted">Belum ada aset. Cari di LottieFiles atau impor file Lottie.</p>
          ) : (
            <ul className="asset-grid">
              {assets.map((a) => (
                <li key={a.id} className="asset-card">
                  <LottiePreview id={a.id} />
                  <strong className="ellipsis" title={a.title}>{a.title}</strong>
                  <small className="muted">
                    {LICENCE_LABELS[a.licence]}
                    {a.author ? ` · ${a.author}` : ""} · {(a.frames / (a.fps || 30)).toFixed(1)} dtk
                  </small>
                  {a.tags.length > 0 && <small className="muted ellipsis">{a.tags.join(", ")}</small>}
                  <button
                    className="btn btn-quiet"
                    disabled={busy !== null}
                    onClick={() =>
                      void run(`rm-${a.id}`, async () => {
                        await api.removeLottieAsset(a.id);
                        await reload();
                      })
                    }
                  >
                    Hapus
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
    </div>
  );
}
