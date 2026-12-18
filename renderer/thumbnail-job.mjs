// The parts of thumbnail.mjs that need no browser: reading the job and writing the Remotion
// project for it. Tested by thumbnail.test.mjs.

import fs from "node:fs";
import path from "node:path";
import { validateScene } from "./validate.mjs";

/** Frames of the 3D thumbnail composition; the last one is the picture. */
export const FRAMES = 30;
/** YouTube took at most 2 MB for years (2 MiB still for Movies), so the app stays under it. */
export const MAX_BYTES = 2 * 1024 * 1024;
export const MAX_TEKS = 40;

/**
 * job.json: { width, height, output, scale?,
 *             title, background }                       template: a frame + the title
 *           { width, height, output, scale?,
 *             scene, teks, sorot? }                     3D: a scene written for the thumbnail
 */
export function readJob(file) {
  const job = JSON.parse(fs.readFileSync(file, "utf8"));
  const positive = (n) => Number.isInteger(n) && n > 0;
  if (!positive(job.width) || !positive(job.height)) throw new Error("Ukuran thumbnail tidak valid.");
  if (!job.output) throw new Error("Job tidak punya lokasi output.");
  job.scale = typeof job.scale === "number" && job.scale > 0 && job.scale <= 4 ? job.scale : 1;
  if (job.scene) {
    if (!fs.existsSync(job.scene)) throw new Error("Adegan thumbnail tidak ditemukan.");
    if (typeof job.teks !== "string" || !job.teks.trim()) throw new Error("Thumbnail butuh teks.");
    if (job.teks.trim().length > MAX_TEKS) throw new Error(`Teks thumbnail paling banyak ${MAX_TEKS} huruf.`);
    job.sorot = typeof job.sorot === "string" && job.sorot.trim() ? job.sorot.trim() : null;
    const problems = validateScene(fs.readFileSync(job.scene, "utf8"), { actorIds: [], wajib3D: true });
    if (problems.length > 0) throw new Error(problems.join("\n"));
    return job;
  }
  if (typeof job.title !== "string" || !job.title.trim()) throw new Error("Thumbnail butuh judul.");
  if (job.background && !fs.existsSync(job.background)) throw new Error("Gambar latar tidak ditemukan.");
  return job;
}

const ENTRY = `import { registerRoot } from "remotion";\nimport { Root } from "./Root";\nregisterRoot(Root);\n`;

/** Writes the entry point and root into jobDir; returns the public dir (or null) for bundle(). */
export function writeProject(jobDir, job, here) {
  fs.mkdirSync(jobDir, { recursive: true });
  fs.writeFileSync(path.join(jobDir, "index.ts"), ENTRY);
  if (job.scene) {
    fs.copyFileSync(job.scene, path.join(jobDir, "scene.tsx"));
    fs.writeFileSync(path.join(jobDir, "dunia3d.tsx"), `export * from "../../Dunia3D";\n`);
    fs.writeFileSync(
      path.join(jobDir, "Thumbnail3D.tsx"),
      `import React from "react";\nimport { AbsoluteFill } from "remotion";\nimport Scene from "./scene";\n` +
        `import { TeksThumbnail } from "../../TeksThumbnail";\n` +
        `export const Thumbnail3D = () => (\n  <AbsoluteFill style={{ background: "#0b0f1a" }}>\n    <Scene />\n` +
        `    <TeksThumbnail teks={${JSON.stringify(job.teks.trim())}} sorot={${JSON.stringify(job.sorot)}} />\n  </AbsoluteFill>\n);\n`,
    );
    fs.writeFileSync(
      path.join(jobDir, "Root.tsx"),
      `import React from "react";\nimport { Composition } from "remotion";\nimport { Thumbnail3D } from "./Thumbnail3D";\n` +
        `export const Root = () => (\n  <Composition id="Thumbnail" component={Thumbnail3D} durationInFrames={${FRAMES}} fps={30} ` +
        `width={${job.width}} height={${job.height}} />\n);\n`,
    );
    return null;
  }
  const publicDir = path.join(jobDir, "public");
  fs.mkdirSync(publicDir, { recursive: true });
  let background = null;
  if (job.background) {
    background = `background${path.extname(job.background) || ".jpg"}`;
    fs.copyFileSync(job.background, path.join(publicDir, background));
  }
  fs.copyFileSync(path.join(here, "Thumbnail.tsx"), path.join(jobDir, "Thumbnail.tsx"));
  fs.writeFileSync(
    path.join(jobDir, "Root.tsx"),
    `import React from "react";\nimport { Composition } from "remotion";\nimport Thumbnail from "./Thumbnail";\n` +
      `export const Root = () => (\n  <Composition id="Thumbnail" component={Thumbnail} durationInFrames={1} fps={30} ` +
      `width={${job.width}} height={${job.height}} defaultProps={{ title: ${JSON.stringify(job.title.trim())}, background: ${JSON.stringify(background)} }} />\n);\n`,
  );
  return publicDir;
}
