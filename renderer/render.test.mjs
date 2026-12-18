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

const DOT = { id: "a1b2c3d4e5f6", file: fixture("lottie-dot.json"), loops: true };

test("check with an asset reports which assets the scene used", SLOW, async () => {
  const r = await runRenderer("check", {
    scenes: [{ file: fixture("with-asset.tsx"), title: "T", narration: "N", durationInFrames: 60 }],
    assets: [DOT],
  });
  assert.equal(r.code, 0, JSON.stringify(r.last));
  assert.deepEqual(r.last, { type: "done", assets: [DOT.id] });
});

test("check rejects an asset the job does not carry", SLOW, async () => {
  const r = await runRenderer("check", {
    scenes: [{ file: fixture("with-asset.tsx"), title: "T", narration: "N", durationInFrames: 60 }],
  });
  assert.equal(r.code, 1);
  assert.match(r.last.message, /pustaka aset kosong/);
});

test("render with a Lottie asset makes a video with every frame", SLOW, async () => {
  const r = await runRenderer("render", {
    scenes: [
      { file: fixture("with-asset.tsx"), title: "Satu", narration: "N", durationInFrames: 75 },
      { file: null, title: "Dua", narration: "N", durationInFrames: 30 },
    ],
    assets: [DOT],
  });
  assert.equal(r.code, 0, JSON.stringify(r.last));
  const frames = spawnSync(
    "ffprobe",
    ["-v", "error", "-count_frames", "-select_streams", "v:0", "-show_entries", "stream=nb_read_frames", "-of", "csv=p=0", r.output],
    { encoding: "utf8" },
  ).stdout.trim().replace(/,+$/, "");
  assert.equal(frames, "105");
});

test("actor mode checks a drawing and writes its still", SLOW, async () => {
  const r = await runRenderer("actor", {
    width: 720,
    height: 720,
    scenes: [{ file: fixture("actor.tsx"), title: "Raka", narration: "", durationInFrames: 30 }],
  });
  assert.equal(r.code, 0, JSON.stringify(r.last));
  assert.deepEqual(r.last, { type: "done" });
  // the renderer writes the still to job.output, whatever its extension
  const head = fs.readFileSync(r.output).subarray(0, 8);
  assert.equal(head.toString("hex"), "89504e470d0a1a0a");
});

test("actor mode rejects a drawing that breaks the rules", SLOW, async () => {
  const r = await runRenderer("actor", {
    scenes: [{ file: fixture("with-actor.tsx"), title: "X", narration: "", durationInFrames: 30 }],
  });
  assert.equal(r.code, 1);
  assert.match(r.last.message, /tidak punya aktor/);
});

test("render places an actor that speaks on its lines", SLOW, async () => {
  const r = await runRenderer("render", {
    scenes: [
      {
        file: fixture("with-actor.tsx"),
        title: "T",
        narration: "N",
        durationInFrames: 30,
        lines: [{ actor: "raka", from: 0, to: 20 }],
      },
    ],
    actors: [{ id: "raka", file: fixture("actor.tsx") }],
  });
  assert.equal(r.code, 0, JSON.stringify(r.last));
  assert.ok(fs.statSync(r.output).size > 1000);
});

test("a line for an actor the job does not carry is refused", SLOW, async () => {
  const r = await runRenderer("render", {
    scenes: [{ file: fixture("good.tsx"), title: "T", narration: "N", durationInFrames: 30, lines: [{ actor: "x", from: 0, to: 5 }] }],
  });
  assert.equal(r.code, 1);
  assert.match(r.last.message, /Waktu bicara/);
});

test("render places a picture actor that speaks on its lines", SLOW, async () => {
  const r = await runRenderer("render", {
    scenes: [
      {
        file: fixture("with-actor.tsx"),
        title: "T",
        narration: "N",
        durationInFrames: 30,
        lines: [{ actor: "raka", from: 0, to: 20 }],
      },
    ],
    actors: [{ id: "raka", images: { biasa: { diam: fixture("pose-diam.png"), bicara: fixture("pose-bicara.png") } } }],
  });
  assert.equal(r.code, 0, JSON.stringify(r.last));
  assert.ok(fs.statSync(r.output).size > 0);
});

test("a picture actor without its plain expression is refused", SLOW, async () => {
  const r = await runRenderer("render", {
    scenes: [{ file: fixture("good.tsx"), title: "T", narration: "N", durationInFrames: 30 }],
    actors: [{ id: "raka", images: { senang: { diam: fixture("pose-diam.png"), bicara: fixture("pose-bicara.png") } } }],
  });
  assert.equal(r.code, 1);
  assert.match(r.last.message, /Gambar aktor raka tidak ditemukan/);
});

test("a picture actor with an unknown expression is refused", SLOW, async () => {
  const pose = { diam: fixture("pose-diam.png"), bicara: fixture("pose-bicara.png") };
  const r = await runRenderer("render", {
    scenes: [{ file: fixture("good.tsx"), title: "T", narration: "N", durationInFrames: 30 }],
    actors: [{ id: "raka", images: { biasa: pose, marah: pose } }],
  });
  assert.equal(r.code, 1);
  assert.match(r.last.message, /Ekspresi aktor raka tidak dikenal/);
});
