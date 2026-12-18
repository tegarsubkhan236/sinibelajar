// Usage: node thumbnail.mjs <job.json>
//
// Draws a YouTube thumbnail as one JPEG (see thumbnail-job.mjs for the job). Two kinds:
//   3D:       job.scene is a Remotion scene Claude wrote for the thumbnail (checked like a video
//             scene, must use <Adegan3D>); the picture is its last frame, with job.teks drawn
//             over it by TeksThumbnail.tsx. Rendering it is also the check of the scene.
//   template: job.background (a frame of the video, or null) with job.title from a fixed
//             template (Thumbnail.tsx). No AI is involved.
// The picture is width x height times job.scale, and under 2 MB.
// stdout: {"type":"done"} exit 0, or {"type":"error","message":"..."} exit 1.

import { bundle } from "@remotion/bundler";
import { ensureBrowser, renderStill, selectComposition } from "@remotion/renderer";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { FRAMES, MAX_BYTES, readJob, writeProject } from "./thumbnail-job.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const LICENSE_KEY = "free-license";
// WebGL for the 3D scene, as in render.mjs.
const CHROMIUM = { gl: "angle" };
const emit = (message) => process.stdout.write(JSON.stringify(message) + "\n");

async function main() {
  const [jobFile] = process.argv.slice(2);
  if (!jobFile) throw new Error("Pemakaian: node thumbnail.mjs <job.json>");
  const job = readJob(jobFile);
  const jobDir = path.join(HERE, ".jobs", crypto.randomUUID().slice(0, 8));
  try {
    await ensureBrowser();
    const publicDir = writeProject(jobDir, job, HERE);
    const serveUrl = await bundle({
      entryPoint: path.join(jobDir, "index.ts"),
      ...(publicDir ? { publicDir } : {}),
    });
    const composition = await selectComposition({ serveUrl, id: "Thumbnail", chromiumOptions: CHROMIUM, logLevel: "error" });
    fs.mkdirSync(path.dirname(job.output), { recursive: true });
    const partial = `${job.output}.part.jpg`;
    // Lower the quality until it fits under the limit (a 1920x1080 picture rarely needs it).
    for (const jpegQuality of [90, 80, 70, 60]) {
      await renderStill({
        composition,
        serveUrl,
        frame: job.scene ? FRAMES - 1 : 0,
        output: partial,
        imageFormat: "jpeg",
        jpegQuality,
        scale: job.scale,
        timeoutInMilliseconds: 90_000,
        licenseKey: LICENSE_KEY,
        chromiumOptions: CHROMIUM,
        logLevel: "error",
      });
      if (fs.statSync(partial).size <= MAX_BYTES) break;
    }
    if (fs.statSync(partial).size > MAX_BYTES) throw new Error("Thumbnail lebih dari 2 MB.");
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
