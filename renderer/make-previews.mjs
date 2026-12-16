// Usage: node make-previews.mjs [style-id ...]
//
// Renders each styles/<id>.tsx (all of them without arguments) as a 75-frame,
// 640x360 silent loop to ../public/styles/<id>.mp4, using render.mjs. Exits
// non-zero when any style fails.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const STYLES = path.join(HERE, "styles");
const OUT = path.join(HERE, "..", "public", "styles");

const all = fs
  .readdirSync(STYLES)
  .filter((f) => f.endsWith(".tsx"))
  .map((f) => f.slice(0, -4))
  .sort();
const ids = process.argv.length > 2 ? process.argv.slice(2) : all;

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "previews-"));
fs.mkdirSync(OUT, { recursive: true });
const failed = [];

for (const id of ids) {
  const file = path.join(STYLES, `${id}.tsx`);
  if (!fs.existsSync(file)) {
    console.error(`${id}: tidak ada ${file}`);
    failed.push(id);
    continue;
  }
  const output = path.join(tmp, `${id}.mp4`);
  const jobFile = path.join(tmp, `${id}.json`);
  fs.writeFileSync(
    jobFile,
    JSON.stringify({
      scenes: [{ file, title: id, narration: "", durationInFrames: 75 }],
      width: 640,
      height: 360,
      fps: 30,
      output,
    }),
  );
  const run = spawnSync(process.execPath, [path.join(HERE, "render.mjs"), "render", jobFile], {
    cwd: HERE,
    encoding: "utf8",
  });
  if (run.status !== 0 || !fs.existsSync(output)) {
    console.error(`${id}: gagal\n${run.stdout.split("\n").filter((l) => l.includes('"error"')).join("\n")}${run.stderr}`);
    failed.push(id);
    continue;
  }
  fs.copyFileSync(output, path.join(OUT, `${id}.mp4`));
  console.log(`${id}: ${fs.statSync(output).size} bytes`);
}

fs.rmSync(tmp, { recursive: true, force: true });
if (failed.length > 0) {
  console.error(`Gagal: ${failed.join(", ")}`);
  process.exit(1);
}
