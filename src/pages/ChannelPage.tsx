import { openUrl } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useState } from "react";
import { api, errorText, type ChannelReport, type ChannelRow, type Learning } from "../api";
import type { Go } from "../App";
import { StatusPill } from "../components/ui";

const PRIVACY: Record<string, string> = {
  public: "Publik",
  unlisted: "Tidak publik",
  private: "Pribadi",
};

const nf = new Intl.NumberFormat("id-ID");

function count(n: number | null | undefined): string {
  return n === null || n === undefined ? "–" : nf.format(n);
}

function when(secs: number): string {
  return new Date(secs * 1000).toLocaleString("id-ID", { dateStyle: "medium", timeStyle: "short" });
}

/** Rows with the most views get the highlight; needs at least two videos with views. */
function bestId(rows: ChannelRow[]): string | null {
  const seen = rows.filter((r) => r.stats && r.stats.views > 0);
  if (seen.length < 2) return null;
  return seen.reduce((a, b) => (b.stats!.views > a.stats!.views ? b : a)).video_id;
}

export function ChannelPage({ go }: { go: Go }) {
  const [report, setReport] = useState<ChannelReport | null>(null);
  const [learning, setLearning] = useState<Learning | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.listChannelVideos().then(setReport, (e) => setError(errorText(e)));
    api.getLearning().then(setLearning, () => undefined);
  }, []);

  const refresh = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      setReport(await api.refreshChannelVideos());
      setLearning(await api.getLearning());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }, []);

  const best = report ? bestId(report.rows) : null;

  return (
    <>
      <div className="page-head">
        <h1>Channel</h1>
        <div className="head-actions">
          <span className="muted">
            {report?.fetched_at
              ? `Terakhir diperbarui ${when(report.fetched_at)}`
              : "Belum pernah diambil"}
          </span>
          <button className="btn btn-primary" disabled={busy} onClick={() => void refresh()}>
            {busy ? "Mengambil…" : "Segarkan"}
          </button>
        </div>
      </div>
      <p className="muted lead-note">
        Video yang diunggah dari aplikasi ini. Angka diambil dari YouTube saat Anda menekan Segarkan.
      </p>

      {error && (
        <p className="step-error" role="alert">
          {error}
        </p>
      )}

      {learning && (
        <section className="notice learning" aria-label="Pelajaran dari channel">
          {!learning.enabled ? (
            <p>Belajar dari channel dimatikan di Pengaturan.</p>
          ) : learning.examples.length === 0 ? (
            <p>
              Belum dipakai: {learning.measured} dari {learning.needed} video yang dibutuhkan sudah
              punya angka. Unggah dan segarkan sampai cukup.
            </p>
          ) : (
            <>
              <p>Dipakai sebagai contoh saat membuat narasi dan caption berikutnya:</p>
              <ol>
                {learning.examples.map((e) => (
                  <li key={e.title}>
                    <strong>{e.title}</strong> ({count(e.views)} tayangan)
                    {e.hook && <small>Hook: {e.hook}</small>}
                  </li>
                ))}
              </ol>
            </>
          )}
          {learning.enabled && learning.kids_measured > 0 && (
            learning.kids_examples.length === 0 ? (
              <p>
                Video anak belajar hanya dari video anak: {learning.kids_measured} dari {learning.needed} sudah
                punya angka.
              </p>
            ) : (
              <>
                <p>Contoh untuk project video anak:</p>
                <ol>
                  {learning.kids_examples.map((e) => (
                    <li key={e.title}>
                      <strong>{e.title}</strong> ({count(e.views)} tayangan)
                      {e.hook && <small>Hook: {e.hook}</small>}
                    </li>
                  ))}
                </ol>
              </>
            )
          )}
        </section>
      )}

      {report && report.rows.length === 0 && (
        <p className="notice">
          Belum ada video yang diunggah. Selesaikan langkah Unggah di sebuah project, lalu kembali ke sini.
        </p>
      )}

      {report && report.rows.length > 0 && (
        <div className="card">
          <table className="table channel-table">
            <thead>
              <tr>
                <th>Video</th>
                <th className="num">Tayangan</th>
                <th className="num">Suka</th>
                <th className="num">Komentar</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              {report.rows.map((r) => (
                <tr key={r.video_id}>
                  <td>
                    <button
                      className="link"
                      onClick={() => go({ page: "project", ws: r.workspace, project: r.project })}
                    >
                      {r.title}
                    </button>
                    <small>
                      {r.project_name} · diunggah {when(r.uploaded_at)}
                    </small>
                    {r.made_for_kids && <StatusPill tone="idle">Anak</StatusPill>}
                    {r.video_id === best && <StatusPill tone="ok">Paling banyak ditonton</StatusPill>}
                  </td>
                  <td className="num">{count(r.stats?.views)}</td>
                  <td className="num">{count(r.stats?.likes)}</td>
                  <td className="num">{count(r.stats?.comments)}</td>
                  <td>
                    {r.missing ? (
                      <StatusPill tone="fail">Tidak ditemukan di YouTube</StatusPill>
                    ) : r.stats ? (
                      r.publish_at && r.stats.privacy === "private" ? (
                        <StatusPill tone="warn">{`Terjadwal ${when(Date.parse(r.publish_at) / 1000)}`}</StatusPill>
                      ) : (
                        <StatusPill tone={r.stats.privacy === "public" ? "ok" : "idle"}>
                          {PRIVACY[r.stats.privacy] ?? r.stats.privacy}
                        </StatusPill>
                      )
                    ) : (
                      "–"
                    )}
                    <button
                      className="link"
                      onClick={() => void openUrl(r.url).catch((e) => setError(errorText(e)))}
                    >
                      Buka
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
