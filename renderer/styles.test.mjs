import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { validateScene } from "./validate.mjs";

// The one style, Dunia 3D, carries the reference of the app's 3D kit in its guide, so its files are
// longer than a plain style guide.
const MAX_CONTOH = 90;
const MAX_PANDUAN = 60;

const dir = fileURLToPath(new URL("./styles/", import.meta.url));
const examples = readdirSync(dir).filter((f) => f.endsWith(".tsx"));
const lines = (text) => text.replace(/\r?\n$/, "").split(/\r?\n/).length;

test("there is at least one style example", () => {
  assert.ok(examples.length > 0);
});

for (const file of examples) {
  const id = file.replace(/\.tsx$/, "");
  test(`style ${id}: example passes the validator and has a guide`, () => {
    const code = readFileSync(dir + file, "utf8");
    assert.deepEqual(validateScene(code, { wajib3D: true }), []);
    assert.ok(lines(code) <= MAX_CONTOH, `${file} has ${lines(code)} lines`);
    assert.ok(existsSync(dir + id + ".md"), `${id}.md is missing`);
    const guide = readFileSync(dir + id + ".md", "utf8");
    assert.ok(lines(guide) <= MAX_PANDUAN, `${id}.md has ${lines(guide)} lines`);
  });
}

// Every guide must have an example too.
for (const file of readdirSync(dir).filter((f) => f.endsWith(".md"))) {
  test(`style ${file}: has an example`, () => {
    assert.ok(existsSync(dir + file.replace(/\.md$/, ".tsx")));
  });
}
