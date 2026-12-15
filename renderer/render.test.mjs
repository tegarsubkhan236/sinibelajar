// Integration tests: these bundle and render for real (the first run downloads Chrome).
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const SLOW = { timeout: 600_000 };

function runRenderer(mode, job) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "sb-render-"));
  const jobFile = path.join(dir, "job.json");
  fs.writeFileSync(jobFile, JSON.stringify({ fps: 30, width: 1280, height: 720, ...job, output: path.join(dir, "out.mp4") }));
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [path.join(HERE, "render.mjs"), mode, jobFile], { cwd: HERE });
    let out = "";
    child.stdout.on("data", (d) => (out += d));
    child.on("close", (code) => {
      const lines = out.split("\n").filter(Boolean).map((l) => JSON.parse(l));
      resolve({ code, lines, last: lines.at(-1), dir, output: path.join(dir, "out.mp4") });
    });
  });
}

const fixture = (name) => path.join(HERE, "fixtures", name);

test("check accepts a working scene", SLOW, async () => {
  const r = await runRenderer("check", {
    scenes: [{ file: fixture("good.tsx"), title: "T", narration: "N", durationInFrames: 60 }],
  });
  assert.equal(r.code, 0, JSON.stringify(r.last));
  assert.deepEqual(r.last, { type: "done" });
});

test("check reports the error of a scene that throws", SLOW, async () => {
  const r = await runRenderer("check", {
    scenes: [{ file: fixture("throws.tsx"), title: "T", narration: "N", durationInFrames: 60 }],
  });
  assert.equal(r.code, 1);
  assert.equal(r.last.type, "error");
  assert.match(r.last.message, /kotak rusak/);
});

test("check rejects an unsafe scene before bundling", SLOW, async () => {
  const r = await runRenderer("check", {
    scenes: [{ file: fixture("unsafe.tsx"), title: "T", narration: "N", durationInFrames: 60 }],
  });
  assert.equal(r.code, 1);
  assert.equal(r.last.type, "error");
  assert.match(r.last.message, /fetch/);
  assert.ok(!r.lines.some((l) => l.message === "Menggabungkan animasi"), "must stop before bundling");
});

test("render joins scenes into one silent 720p video", SLOW, async () => {
  const r = await runRenderer("render", {
    scenes: [
      { file: null, title: "Satu", narration: "Adegan pertama.", durationInFrames: 60 },
      { file: null, title: "Dua", narration: "Adegan kedua.", durationInFrames: 60 },
    ],
  });
  assert.equal(r.code, 0, JSON.stringify(r.last));
  assert.deepEqual(r.last, { type: "done" });
  assert.ok(r.lines.some((l) => l.type === "progress" && l.value > 0.2));

  const probe = (args) =>
    spawnSync("ffprobe", ["-v", "error", ...args, r.output], { encoding: "utf8" })
      .stdout.trim()
      .replace(/,+$/, "");
  assert.equal(probe(["-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0"]), "1280,720");
  const seconds = Number(probe(["-show_entries", "format=duration", "-of", "csv=p=0"]));
  assert.ok(Math.abs(seconds - 4) < 0.1, `duration ${seconds}`);
  assert.equal(probe(["-select_streams", "a", "-show_entries", "stream=codec_type", "-of", "csv=p=0"]), "");
});
