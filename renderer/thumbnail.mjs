// Usage: node thumbnail.mjs <job.json>
//
// job.json: { title: string, background: string|null, width, height, output }
//   background is a JPEG/PNG path (a frame of the video) or null for a plain paper card.
//
// Draws a YouTube thumbnail from a fixed template: no AI is involved, so it costs no tokens.
// stdout: {"type":"done"} exit 0, or {"type":"error","message":"..."} exit 1.

import { bundle } from "@remotion/bundler";
import { ensureBrowser, renderStill, selectComposition } from "@remotion/renderer";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const LICENSE_KEY = "free-license";
const emit = (message) => process.stdout.write(JSON.stringify(message) + "\n");

function readJob(file) {
  const job = JSON.parse(fs.readFileSync(file, "utf8"));
  const positive = (n) => Number.isInteger(n) && n > 0;
  if (typeof job.title !== "string" || !job.title.trim()) throw new Error("Thumbnail butuh judul.");
  if (!positive(job.width) || !positive(job.height)) throw new Error("Ukuran thumbnail tidak valid.");
  if (!job.output) throw new Error("Job tidak punya lokasi output.");
  if (job.background && !fs.existsSync(job.background)) throw new Error("Gambar latar tidak ditemukan.");
  return job;
}

function writeProject(jobDir, job) {
  const publicDir = path.join(jobDir, "public");
  fs.mkdirSync(publicDir, { recursive: true });
  let background = null;
  if (job.background) {
    background = `background${path.extname(job.background) || ".jpg"}`;
    fs.copyFileSync(job.background, path.join(publicDir, background));
  }
  fs.copyFileSync(path.join(HERE, "Thumbnail.tsx"), path.join(jobDir, "Thumbnail.tsx"));
  fs.writeFileSync(
    path.join(jobDir, "Root.tsx"),
    `import React from "react";\nimport { Composition } from "remotion";\nimport Thumbnail from "./Thumbnail";\n` +
      `export const Root = () => (\n  <Composition id="Thumbnail" component={Thumbnail} durationInFrames={1} fps={30} ` +
      `width={${job.width}} height={${job.height}} defaultProps={{ title: ${JSON.stringify(job.title.trim())}, background: ${JSON.stringify(background)} }} />\n);\n`,
  );
  fs.writeFileSync(
    path.join(jobDir, "index.ts"),
    `import { registerRoot } from "remotion";\nimport { Root } from "./Root";\nregisterRoot(Root);\n`,
  );
  return publicDir;
}

async function main() {
  const [jobFile] = process.argv.slice(2);
  if (!jobFile) throw new Error("Pemakaian: node thumbnail.mjs <job.json>");
  const job = readJob(jobFile);
  const jobDir = path.join(HERE, ".jobs", crypto.randomUUID().slice(0, 8));
  try {
    await ensureBrowser();
    const publicDir = writeProject(jobDir, job);
    const serveUrl = await bundle({ entryPoint: path.join(jobDir, "index.ts"), publicDir });
    const composition = await selectComposition({ serveUrl, id: "Thumbnail", logLevel: "error" });
    fs.mkdirSync(path.dirname(job.output), { recursive: true });
    const partial = `${job.output}.part.jpg`;
    await renderStill({
      composition,
      serveUrl,
      frame: 0,
      output: partial,
      imageFormat: "jpeg",
      jpegQuality: 88,
      timeoutInMilliseconds: 90_000,
      licenseKey: LICENSE_KEY,
      logLevel: "error",
    });
    fs.renameSync(partial, job.output);
  } finally {
    fs.rmSync(jobDir, { recursive: true, force: true });
  }
  emit({ type: "done" });
}

main().then(
  () => process.exit(0),
  (error) => {
    const text = String(error?.message ?? error).replace(/\u001b\[[0-9;]*m/g, "").trim();
    emit({ type: "error", message: text.length > 1500 ? `${text.slice(0, 1500)}…` : text });
    process.exit(1);
  },
);
