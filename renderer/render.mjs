// Usage: node render.mjs <check|render> <job.json>
//
// job.json: { scenes: [{ file: string|null, title, narration, durationInFrames }],
//             width, height, fps, output, assets?: [{ id, file, loops }] }
//   file === null renders the plain Fallback scene for that entry.
//   assets are Lottie JSON files from the app's library; scenes place them with
//   `import { Aset } from "./aset"` and `<Aset id="..."/>`.
//
// stdout, one JSON object per line:
//   {"type":"progress","value":0..1,"message":"..."}
//   {"type":"done"}                      exit code 0 (check with assets adds "assets": [ids used])
//   {"type":"error","message":"..."}     exit code 1
//
// check:  validates the (single) scene, bundles it and renders a few still frames.
// render: renders all scenes, one after another, to one silent h264 mp4 at job.output.

import { bundle } from "@remotion/bundler";
import { ensureBrowser, renderMedia, renderStill, selectComposition } from "@remotion/renderer";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { usedAssetIds, validateScene } from "./validate.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const LICENSE_KEY = "free-license"; // individuals and teams of up to 3 people
const BROWSER_TIMEOUT_MS = 90_000;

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
  return job;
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
  const imports = job.scenes.map((_, i) => `import Scene${i} from "./scene-${i}";`).join("\n");
  const sequences = job.scenes
    .map(
      (s, i) =>
        `    <Series.Sequence durationInFrames={${s.durationInFrames}}><Scene${i} /></Series.Sequence>`,
    )
    .join("\n");
  fs.writeFileSync(
    path.join(jobDir, "Video.tsx"),
    `import React from "react";\nimport { Series } from "remotion";\n${imports}\n` +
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

/** Validates every scene file against the job's asset ids. */
function validateFiles(job) {
  const assetIds = job.assets.map((a) => a.id);
  for (const scene of job.scenes) {
    if (!scene.file) continue;
    const problems = validateScene(fs.readFileSync(scene.file, "utf8"), { assetIds });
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
  if (!["check", "render"].includes(mode) || !jobFile) {
    throw new Error("Pemakaian: node render.mjs <check|render> <job.json>");
  }
  const job = readJob(jobFile);
  const jobDir = path.join(HERE, ".jobs", crypto.randomUUID().slice(0, 8));
  let extra = {};
  try {
    if (mode === "check") extra = await check(jobDir, job);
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
