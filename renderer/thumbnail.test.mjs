// Checks reading a thumbnail job and the Remotion project written for it. No browser needed.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { FRAMES, MAX_TEKS, readJob, writeProject } from "./thumbnail-job.mjs";

const SCENE = `
import React from "react";
import { Adegan3D, Gedung, Tanah } from "./dunia3d";

export default function Scene() {
  return (
    <Adegan3D kamera={[{ frame: 0, posisi: [100, 60, 100], lihat: [0, 20, 0] }]} langit="senja">
      <Tanah />
      <Gedung posisi={[30, 0, 0]} tinggi={80} />
    </Adegan3D>
  );
}
`;

function tmp() {
  return fs.mkdtempSync(path.join(os.tmpdir(), "thumb-"));
}

function job(dir, fields) {
  const file = path.join(dir, "job.json");
  fs.writeFileSync(file, JSON.stringify({ width: 1280, height: 720, output: path.join(dir, "out.jpg"), ...fields }));
  return file;
}

function scene(dir, source = SCENE) {
  const file = path.join(dir, "scene.tsx");
  fs.writeFileSync(file, source);
  return file;
}

test("a 3D job is read with its text, yellow word and scale", () => {
  const dir = tmp();
  const read = readJob(job(dir, { scene: scene(dir), teks: "  Kenapa Langit Biru?  ", sorot: " Biru ", scale: 1.5 }));
  assert.equal(read.scale, 1.5);
  assert.equal(read.sorot, "Biru");
});

test("a 3D job without text, with too much text or with a bad scene is refused", () => {
  const dir = tmp();
  assert.throws(() => readJob(job(dir, { scene: scene(dir), teks: " " })), /butuh teks/);
  assert.throws(() => readJob(job(dir, { scene: scene(dir), teks: "a".repeat(MAX_TEKS + 1) })), /paling banyak/);
  assert.throws(() => readJob(job(dir, { scene: path.join(dir, "missing.tsx"), teks: "A" })), /tidak ditemukan/);
  const flat = scene(dir, `export default function Scene() { return <div />; }`);
  assert.throws(() => readJob(job(dir, { scene: flat, teks: "A" })));
});

test("an odd scale falls back to 1 and a bad size is refused", () => {
  const dir = tmp();
  assert.equal(readJob(job(dir, { title: "Judul", scale: 9 })).scale, 1);
  assert.throws(() => readJob(job(dir, { title: "Judul", width: 0 })), /Ukuran/);
  assert.throws(() => readJob(job(dir, { title: " " })), /butuh judul/);
});

test("the 3D project renders the scene under the big text for the last frame", () => {
  const dir = tmp();
  const read = readJob(job(dir, { scene: scene(dir), teks: "Kenapa Langit Biru?", sorot: "Biru", height: 1280, width: 720 }));
  const jobDir = path.join(dir, ".jobs", "x");
  assert.equal(writeProject(jobDir, read, dir), null);
  assert.equal(fs.readFileSync(path.join(jobDir, "scene.tsx"), "utf8"), SCENE);
  assert.match(fs.readFileSync(path.join(jobDir, "dunia3d.tsx"), "utf8"), /\.\.\/\.\.\/Dunia3D/);
  const page = fs.readFileSync(path.join(jobDir, "Thumbnail3D.tsx"), "utf8");
  assert.match(page, /teks=\{"Kenapa Langit Biru\?"\}/);
  assert.match(page, /sorot=\{"Biru"\}/);
  const root = fs.readFileSync(path.join(jobDir, "Root.tsx"), "utf8");
  assert.match(root, new RegExp(`durationInFrames=\\{${FRAMES}\\}`));
  assert.match(root, /width=\{720\} height=\{1280\}/);
});

test("the template project still takes a title and a background", () => {
  const dir = tmp();
  const bg = path.join(dir, "frame.jpg");
  fs.writeFileSync(bg, "x");
  fs.writeFileSync(path.join(dir, "Thumbnail.tsx"), "export default () => null;\n");
  const read = readJob(job(dir, { title: "Judul", background: bg }));
  const publicDir = writeProject(path.join(dir, ".jobs", "y"), read, dir);
  assert.ok(fs.existsSync(path.join(publicDir, "background.jpg")));
  assert.match(fs.readFileSync(path.join(dir, ".jobs", "y", "Root.tsx"), "utf8"), /title: "Judul"/);
});
