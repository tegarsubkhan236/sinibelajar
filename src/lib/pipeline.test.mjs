import test from "node:test";
import assert from "node:assert/strict";
import {
  channelTotals,
  initialStep,
  pipelineCells,
  projectStatus,
  sortByAttention,
  stepsDone,
  usedSteps,
} from "./pipeline.ts";

const ORDER = ["narration", "cast", "audio", "video", "combine", "caption", "upload"];

/** statuses: array of up to 7 statuses in pipeline order, the rest "empty". */
function proj(statuses, errors = {}) {
  const steps = {};
  ORDER.forEach((s, i) => {
    steps[s] = { status: statuses[i] ?? "empty", error: errors[s] ?? null };
  });
  return { id: "p", name: "P", prompt: "", steps, fallback_scenes: [] };
}

const done = (n) => Array.from({ length: n }, () => "done");

test("status berjalan menang atas semuanya", () => {
  const p = proj(["done", "done", "done", "done"], { audio: "gagal" });
  const s = projectStatus(p, "video");
  assert.equal(s.label, "Berjalan");
  assert.equal(s.rank, 0);
  assert.equal(s.tone, "run");
});

test("gagal lebih dulu dari perlu dibuat ulang", () => {
  const p = proj(["done", "done", "done", "stale"], { audio: "boom" });
  assert.equal(projectStatus(p, null).label, "Gagal");
  assert.equal(projectStatus(p, null).rank, 1);
});

test("perlu dibuat ulang bila ada langkah stale", () => {
  const p = proj(["done", "done", "done", "stale"]);
  const s = projectStatus(p, null);
  assert.deepEqual([s.label, s.tone, s.rank], ["Perlu dibuat ulang", "warn", 2]);
});

test("siap diunggah, lalu terunggah", () => {
  const ready = projectStatus(proj(done(6)), null);
  assert.deepEqual([ready.label, ready.tone, ready.rank], ["Siap diunggah", "ok", 3]);
  const all = projectStatus(proj(done(7)), null);
  assert.deepEqual([all.label, all.tone, all.rank], ["Terunggah", "done", 5]);
});

test("belum selesai", () => {
  const p = proj(["done", "done"]);
  const s = projectStatus(p, null);
  assert.deepEqual([s.label, s.tone, s.rank], ["Belum selesai", "idle", 4]);
  assert.equal(stepsDone(p), 2);
});

test("sel pipeline", () => {
  const p = proj(["done", "done", "done", "empty"]);
  assert.deepEqual(pipelineCells(p, "video"), ["done", "done", "done", "run", "empty", "empty", "empty"]);
  const q = proj(["done", "done", "done", "stale"]);
  assert.equal(pipelineCells(q, null)[3], "stale");
});

test("urutan perhatian", () => {
  const rows = [
    { name: "A", project: proj(done(7)), running: null },
    { name: "Z", project: proj(["done", "done"]), running: "audio" },
    { name: "M", project: proj(done(6)), running: null },
  ];
  const copy = [...rows];
  const out = sortByAttention(rows);
  assert.deepEqual(out.map((r) => r.name), ["Z", "M", "A"]);
  assert.deepEqual(rows, copy);
});

test("urutan perhatian: nama sama rank, tanpa peka huruf besar", () => {
  const rows = [
    { name: "beta", project: proj(["done", "done"]), running: null },
    { name: "Alfa", project: proj(["done", "done"]), running: null },
  ];
  assert.deepEqual(sortByAttention(rows).map((r) => r.name), ["Alfa", "beta"]);
});

test("total channel kosong", () => {
  assert.deepEqual(channelTotals([]), { uploaded: 0, views: null });
  assert.deepEqual(channelTotals([{ missing: false, stats: null }]), { uploaded: 1, views: null });
});

test("total channel menjumlah views dan melewati yang hilang", () => {
  const rows = [
    { missing: false, stats: { views: 10 } },
    { missing: false, stats: { views: 5 } },
    { missing: true, stats: null },
  ];
  assert.deepEqual(channelTotals(rows), { uploaded: 2, views: 15 });
});

test("langkah awal", () => {
  assert.equal(initialStep(proj(["done", "done", "done", "done"]), "caption"), "caption");
  assert.equal(initialStep(proj(["done", "done", "done"]), null), "video");
  assert.equal(initialStep(proj(done(7)), null), "upload");
});

import { formatDuration, previewFile } from "./pipeline.ts";

test("pratinjau memakai video hasil gabung hanya bila gabung selesai", () => {
  const v = { final: 1, video: 1 };
  assert.equal(previewFile(proj(done(5)), v), "final");
});

test("pratinjau kembali ke video bila gabung kedaluwarsa", () => {
  const v = { final: 1, video: 2 };
  assert.equal(previewFile(proj(["done", "done", "done", "done", "stale"]), v), "video");
  assert.equal(previewFile(proj(["done", "done", "done", "done", "empty"]), v), "video");
});

test("pratinjau: hanya satu berkas ada, atau tidak ada", () => {
  assert.equal(previewFile(proj(["done", "done", "done", "done", "stale"]), { final: 1, video: null }), "final");
  assert.equal(previewFile(proj(["done", "done"]), { final: null, video: 3 }), "video");
  assert.equal(previewFile(proj([]), { final: null, video: null }), null);
});

test("durasi m:ss membulatkan total dulu", () => {
  assert.equal(formatDuration(119.6), "2:00");
  assert.equal(formatDuration(72), "1:12");
  assert.equal(formatDuration(5.2), "0:05");
});

test("tanpa suara (Lemo): suara dan gabung dilewati", () => {
  // narasi, aktor, suara, video, gabung, caption, unggah
  const p = proj(["done", "done", "empty", "done", "empty", "done", "done"]);
  assert.deepEqual(pipelineCells(p, null, true), ["done", "done", "skip", "done", "skip", "done", "done"]);
  assert.equal(stepsDone(p, true), 5);
  assert.equal(projectStatus(p, null, true).label, "Terunggah");
  assert.equal(projectStatus(p, null).label, "Terunggah", "unggah selesai berarti terunggah");
  assert.equal(initialStep(proj(["done", "done"]), null, true), "video");
  assert.deepEqual(usedSteps(true), ["narration", "cast", "video", "caption", "upload"]);
  // Suara lama yang usang tidak membuat project Lemo "perlu dibuat ulang".
  const old = proj(["done", "done", "stale", "done", "stale", "done"]);
  assert.equal(projectStatus(old, null, true).label, "Siap diunggah");
});

test("pratinjau tanpa suara memakai video akhir dari langkah video", () => {
  const p = proj(["done", "done", "empty", "done", "empty"]);
  assert.equal(previewFile(p, { final: 2, video: 1 }, true), "final");
  assert.equal(previewFile(p, { final: 2, video: 1 }), "video");
});

test("langkah aktor ada tepat setelah narasi", () => {
  assert.deepEqual(usedSteps().slice(0, 3), ["narration", "cast", "audio"]);
  const p = proj(["done", "empty"]);
  assert.equal(initialStep(p, null), "cast");
  assert.equal(initialStep(p, null, true), "cast");
});
