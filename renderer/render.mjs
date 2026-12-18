// Usage: node render.mjs <check|render|actor> <job.json>
//
// job.json: { scenes: [{ file: string|null, title, narration, durationInFrames,
//                        lines?: [{ actor, from, to }] }],
//             width, height, fps, output, assets?: [{ id, file, loops }],
//             actors?: [{ id, file } | { id, images: { <ekspresi>: { diam, bicara } } }] }
//   file === null renders the plain Fallback scene for that entry.
//   assets are Lottie JSON files from the app's library; scenes place them with
//   `import { Aset } from "./aset"` and `<Aset id="..."/>`.
//   actors are actor drawings (one component each); scenes place them with
//   `import { Aktor } from "./aktor"` and `<Aktor id="..."/>`. A scene's lines say which
//   actor speaks when (frames from the scene start); the actor's mouth follows them.
//
// stdout, one JSON object per line:
//   {"type":"progress","value":0..1,"message":"..."}
//   {"type":"done"}                      exit code 0 (check with assets adds "assets": [ids used])
//   {"type":"error","message":"..."}     exit code 1
//
// check:  validates the (single) scene, bundles it and renders a few still frames.
// render: renders all scenes, one after another, to one silent h264 mp4 at job.output.
// actor:  the (single) scene file is an actor drawing: checks it, then writes a still of the
//         actor to job.output (png).

import { bundle } from "@remotion/bundler";
import { ensureBrowser, renderMedia, renderStill, selectComposition } from "@remotion/renderer";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { usedAssetIds, validateActor, validateScene } from "./validate.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const LICENSE_KEY = "free-license"; // individuals and teams of up to 3 people
const BROWSER_TIMEOUT_MS = 90_000;
const ACTOR_ID = /^[a-z0-9][a-z0-9-]{0,47}$/;

const emit = (message) => process.stdout.write(JSON.stringify(message) + "\n");
let lastValue = -1;
let lastMessage = "";
/** Skips updates that change less than 1% and keep the same message. */
const progress = (value, message) => {
  if (message === lastMessage && value - lastValue < 0.01) return;
  lastValue = value;
  lastMessage = message;
  emit({ type: "progress", value, message });
};

function cleanMessage(error) {
  const text = String(error?.message ?? error)
    // eslint-disable-next-line no-control-regex
    .replace(/\u001b\[[0-9;]*m/g, "")
    .trim();
  return text.length > 1500 ? `${text.slice(0, 1500)}…` : text;
}

function readJob(file) {
  const job = JSON.parse(fs.readFileSync(file, "utf8"));
  const positive = (n) => Number.isInteger(n) && n > 0;
  if (!Array.isArray(job.scenes) || job.scenes.length === 0) throw new Error("Job tidak berisi adegan.");
  if (!job.scenes.every((s) => positive(s.durationInFrames))) throw new Error("Durasi adegan harus bilangan bulat positif.");
  if (!positive(job.width) || !positive(job.height)) throw new Error("Ukuran video tidak valid.");
  job.fps = positive(job.fps) ? job.fps : 30;
  job.assets = job.assets ?? [];
  if (!Array.isArray(job.assets)) throw new Error("Daftar aset tidak valid.");
  for (const a of job.assets) {
    if (typeof a?.id !== "string" || !/^[0-9a-f]{12}$/.test(a.id)) throw new Error("Id aset tidak valid.");
    if (typeof a.file !== "string" || !fs.existsSync(a.file)) throw new Error(`File aset ${a.id} tidak ditemukan.`);
  }
  job.actors = job.actors ?? [];
  if (!Array.isArray(job.actors)) throw new Error("Daftar aktor tidak valid.");
  for (const a of job.actors) {
    if (typeof a?.id !== "string" || !ACTOR_ID.test(a.id)) throw new Error("Id aktor tidak valid.");
    if (a.images !== undefined) checkPictures(a);
    else if (typeof a.file !== "string" || !fs.existsSync(a.file)) throw new Error(`Gambar aktor ${a.id} tidak ditemukan.`);
  }
  const known = new Set(job.actors.map((a) => a.id));
  for (const scene of job.scenes) {
    scene.lines = scene.lines ?? [];
    const okLine = (l) =>
      known.has(l?.actor) && Number.isInteger(l.from) && Number.isInteger(l.to) && l.from >= 0 && l.to >= l.from;
    if (!Array.isArray(scene.lines) || !scene.lines.every(okLine)) throw new Error("Waktu bicara aktor tidak valid.");
  }
  return job;
}

const EXPRESSIONS = ["biasa", "senang", "kaget", "serius", "sedih"];

/** A picture actor: known expressions only, "biasa" required, both mouth pictures present as PNG. */
function checkPictures(a) {
  const missing = () => new Error(`Gambar aktor ${a.id} tidak ditemukan.`);
  if (typeof a.images !== "object" || a.images === null || Array.isArray(a.images)) throw missing();
  if (!a.images.biasa) throw missing();
  for (const [ekspresi, pose] of Object.entries(a.images)) {
    if (!EXPRESSIONS.includes(ekspresi)) throw new Error(`Ekspresi aktor ${a.id} tidak dikenal: ${ekspresi}.`);
    for (const f of [pose?.diam, pose?.bicara]) {
      if (typeof f !== "string" || !f.toLowerCase().endsWith(".png") || !fs.existsSync(f)) throw missing();
    }
  }
}

/** Writes the entry point, root and one module per scene into jobDir. */
function writeProject(jobDir, job) {
  fs.mkdirSync(jobDir, { recursive: true });
  job.scenes.forEach((scene, i) => {
    const target = path.join(jobDir, `scene-${i}.tsx`);
    if (scene.file) {
      fs.copyFileSync(scene.file, target);
    } else {
      fs.writeFileSync(
        target,
        `import React from "react";\nimport Fallback from "../../Fallback";\n` +
          `export default function FallbackScene() {\n` +
          `  return <Fallback title={${JSON.stringify(scene.title ?? "")}} narration={${JSON.stringify(scene.narration ?? "")}} />;\n}\n`,
      );
    }
  });

  writeAssets(jobDir, job.assets);
  writeActors(jobDir, job.actors);
  const imports = job.scenes.map((_, i) => `import Scene${i} from "./scene-${i}";`).join("\n");
  const sequences = job.scenes
    .map((s, i) => {
      const inner =
        s.lines.length > 0
          ? `<AdeganPercakapan lines={${JSON.stringify(s.lines)}}><Scene${i} /></AdeganPercakapan>`
          : `<Scene${i} />`;
      return `    <Series.Sequence durationInFrames={${s.durationInFrames}}>${inner}</Series.Sequence>`;
    })
    .join("\n");
  fs.writeFileSync(
    path.join(jobDir, "Video.tsx"),
    `import React from "react";\nimport { Series } from "remotion";\nimport { AdeganPercakapan } from "../../Aktor";\n${imports}\n` +
      `export const Video = () => (\n  <Series>\n${sequences}\n  </Series>\n);\n`,
  );

  const total = job.scenes.reduce((sum, s) => sum + s.durationInFrames, 0);
  fs.writeFileSync(
    path.join(jobDir, "Root.tsx"),
    `import React from "react";\nimport { Composition } from "remotion";\nimport { Video } from "./Video";\n` +
      `export const Root = () => (\n  <Composition id="Video" component={Video} durationInFrames={${total}} ` +
      `fps={${job.fps}} width={${job.width}} height={${job.height}} />\n);\n`,
  );
  fs.writeFileSync(
    path.join(jobDir, "index.ts"),
    `import { registerRoot } from "remotion";\nimport { Root } from "./Root";\nregisterRoot(Root);\n`,
  );
  return total;
}

/** Copies the job's Lottie files and writes the "./aset" module that scenes import. */
function writeAssets(jobDir, assets) {
  fs.mkdirSync(path.join(jobDir, "assets"), { recursive: true });
  const imports = [];
  const entries = [];
  assets.forEach((a, i) => {
    fs.copyFileSync(a.file, path.join(jobDir, "assets", `${a.id}.json`));
    imports.push(`import a${i} from "./assets/${a.id}.json";`);
    entries.push(`  ${JSON.stringify(a.id)}: { data: a${i}, loops: ${a.loops !== false} },`);
  });
  fs.writeFileSync(
    path.join(jobDir, "aset.tsx"),
    `import { makeAset } from "../../Aset";
${imports.join("\n")}
` +
      `export const Aset = makeAset({
${entries.join("\n")}
});
`,
  );
}

/**
 * Copies the job's actor drawings and pictures and writes the "./aktor" module that scenes import.
 * A drawing is a component; pictures become one with makeGambarFoto.
 */
function writeActors(jobDir, actors) {
  fs.mkdirSync(path.join(jobDir, "actors"), { recursive: true });
  const imports = [];
  const entries = [];
  actors.forEach((a, i) => {
    if (a.images) {
      const poses = [];
      Object.entries(a.images).forEach(([ekspresi, pose], j) => {
        for (const [kind, file] of [["diam", pose.diam], ["bicara", pose.bicara]]) {
          const name = `${a.id}-${ekspresi}-${kind}.png`;
          fs.copyFileSync(file, path.join(jobDir, "actors", name));
          imports.push(`import p${i}_${j}_${kind} from "./actors/${name}";`);
        }
        poses.push(`${JSON.stringify(ekspresi)}: { diam: p${i}_${j}_diam, bicara: p${i}_${j}_bicara }`);
      });
      entries.push(`  ${JSON.stringify(a.id)}: makeGambarFoto({ ${poses.join(", ")} }),`);
    } else {
      fs.copyFileSync(a.file, path.join(jobDir, "actors", `${a.id}.tsx`));
      imports.push(`import k${i} from "./actors/${a.id}";`);
      entries.push(`  ${JSON.stringify(a.id)}: k${i},`);
    }
  });
  fs.writeFileSync(
    path.join(jobDir, "aktor.tsx"),
    `import { makeAktor, makeGambarFoto } from "../../Aktor";\n${imports.join("\n")}\n` +
      `export const Aktor = makeAktor({\n${entries.join("\n")}\n});\n`,
  );
}

/** Validates every scene file against the job's asset and actor ids, and every actor drawing. */
function validateFiles(job) {
  const assetIds = job.assets.map((a) => a.id);
  const actorIds = job.actors.map((a) => a.id);
  for (const actor of job.actors) {
    if (!actor.file) continue; // pictures, not code
    const problems = validateActor(fs.readFileSync(actor.file, "utf8"));
    if (problems.length > 0) throw new Error(`Gambar aktor ${actor.id}:\n${problems.join("\n")}`);
  }
  for (const scene of job.scenes) {
    if (!scene.file) continue;
    const problems = validateScene(fs.readFileSync(scene.file, "utf8"), { assetIds, actorIds });
    if (problems.length > 0) throw new Error(problems.join("\n"));
  }
}

async function prepare(jobDir, job) {
  progress(0.02, "Menyiapkan browser (pertama kali mengunduh Chrome, bisa beberapa menit)");
  await ensureBrowser();
  writeProject(jobDir, job);
  const serveUrl = await bundle({
    entryPoint: path.join(jobDir, "index.ts"),
    onProgress: (percent) => progress(0.05 + 0.15 * (percent / 100), "Menggabungkan animasi"),
  });
  const composition = await selectComposition({ serveUrl, id: "Video", logLevel: "error" });
  return { serveUrl, composition };
}

async function check(jobDir, job) {
  if (job.scenes.length !== 1) throw new Error("Mode check hanya menerima satu adegan.");
  const [scene] = job.scenes;
  validateFiles(job);
  const { serveUrl, composition } = await prepare(jobDir, job);
  const last = scene.durationInFrames - 1;
  const frames = [...new Set([0, Math.floor(last / 2), last])];
  for (const [n, frame] of frames.entries()) {
    progress(0.2 + 0.8 * (n / frames.length), "Memeriksa tampilan adegan");
    await renderStill({
      composition,
      serveUrl,
      frame,
      output: path.join(jobDir, `check-${frame}.png`),
      timeoutInMilliseconds: BROWSER_TIMEOUT_MS,
      licenseKey: LICENSE_KEY,
      logLevel: "error",
    });
  }
  return job.assets.length > 0 && scene.file ? { assets: usedAssetIds(fs.readFileSync(scene.file, "utf8")) } : {};
}

/**
 * Checks one actor drawing and writes its still: the drawing is placed through the real
 * <Aktor> wrapper (so the app's contract is what gets tested), once still and once speaking.
 */
async function actor(jobDir, job) {
  if (job.scenes.length !== 1 || !job.scenes[0].file) throw new Error("Mode actor hanya menerima satu gambar.");
  if (!job.output) throw new Error("Job tidak punya lokasi output.");
  const drawing = job.scenes[0].file;
  const problems = validateActor(fs.readFileSync(drawing, "utf8"));
  if (problems.length > 0) throw new Error(problems.join("\n"));
  const half = Math.max(1, Math.floor(job.scenes[0].durationInFrames / 2));
  const scene = path.join(jobDir, "preview.tsx");
  fs.mkdirSync(jobDir, { recursive: true });
  fs.writeFileSync(
    scene,
    `import React from "react";\nimport { AbsoluteFill } from "remotion";\nimport { Aktor } from "./aktor";\n` +
      `export default function Preview() {\n  return (\n    <AbsoluteFill style={{ background: "#f4f1ea" }}>\n` +
      `      <Aktor id="tokoh" ekspresi="senang" style={{ position: "absolute", left: "10%", top: "5%", width: "80%", height: "90%" }} />\n` +
      `    </AbsoluteFill>\n  );\n}\n`,
  );
  const preview = {
    ...job,
    scenes: [{ ...job.scenes[0], file: scene, lines: [{ actor: "tokoh", from: half, to: job.scenes[0].durationInFrames }] }],
    actors: [{ id: "tokoh", file: drawing }],
    assets: [],
  };
  const { serveUrl, composition } = await prepare(jobDir, preview);
  fs.mkdirSync(path.dirname(job.output), { recursive: true });
  const frames = [half + 1, 0];
  for (const [n, frame] of frames.entries()) {
    progress(0.2 + 0.8 * (n / frames.length), "Memeriksa gambar tokoh");
    await renderStill({
      composition,
      serveUrl,
      frame,
      output: frame === 0 ? job.output : path.join(jobDir, `speaking-${frame}.png`),
      timeoutInMilliseconds: BROWSER_TIMEOUT_MS,
      licenseKey: LICENSE_KEY,
      logLevel: "error",
    });
  }
}

async function render(jobDir, job) {
  if (!job.output) throw new Error("Job tidak punya lokasi output.");
  validateFiles(job);
  const { serveUrl, composition } = await prepare(jobDir, job);
  fs.mkdirSync(path.dirname(job.output), { recursive: true });
  const partial = `${job.output}.part.mp4`;
  await renderMedia({
    composition,
    serveUrl,
    codec: "h264",
    muted: true,
    outputLocation: partial,
    timeoutInMilliseconds: BROWSER_TIMEOUT_MS,
    licenseKey: LICENSE_KEY,
    logLevel: "error",
    onProgress: ({ progress: p }) => progress(0.2 + 0.8 * p, "Merender video"),
  });
  fs.renameSync(partial, job.output);
}

async function main() {
  const [mode, jobFile] = process.argv.slice(2);
  if (!["check", "render", "actor"].includes(mode) || !jobFile) {
    throw new Error("Pemakaian: node render.mjs <check|render|actor> <job.json>");
  }
  const job = readJob(jobFile);
  const jobDir = path.join(HERE, ".jobs", crypto.randomUUID().slice(0, 8));
  let extra = {};
  try {
    if (mode === "check") extra = await check(jobDir, job);
    else if (mode === "actor") await actor(jobDir, job);
    else await render(jobDir, job);
  } finally {
    fs.rmSync(jobDir, { recursive: true, force: true });
  }
  emit({ type: "done", ...extra });
}

main().then(
  () => process.exit(0),
  (error) => {
    emit({ type: "error", message: cleanMessage(error) });
    process.exit(1);
  },
);
