import assert from "node:assert/strict";
import { test } from "node:test";
import { validateScene } from "./validate.mjs";

const GOOD = `
import React from "react";
import type { CSSProperties } from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

export default function Scene() {
  const frame = useCurrentFrame();
  const { fps, width } = useVideoConfig();
  const grow = spring({ frame, fps });
  const style: CSSProperties = { background: "#fff", opacity: interpolate(frame, [0, 10], [0, 1]) };
  return (
    <AbsoluteFill style={style}>
      <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width={width * grow}>
        <defs><linearGradient id="g" /></defs>
        <rect width="100" height="100" fill="url(#g)" />
      </svg>
    </AbsoluteFill>
  );
}
`;

function wrap(body, imports = "") {
  return `import React from "react";\n${imports}\nexport default function Scene() {\n${body}\n  return <div />;\n}\n`;
}

function assertRejected(source, pattern) {
  const errors = validateScene(source);
  assert.ok(errors.length > 0, "expected the scene to be rejected");
  assert.ok(
    errors.some((e) => pattern.test(e)),
    `no error matched ${pattern}: ${JSON.stringify(errors)}`,
  );
}

test("a normal scene passes, including the svg namespace", () => {
  assert.deepEqual(validateScene(GOOD), []);
});

test("property names that look forbidden are fine", () => {
  const src = wrap(`const o = { window: 1, process: 2, fetch: 3 }; const n = o.document ?? o.window;`);
  assert.deepEqual(validateScene(src), []);
});

test("rejects imports other than react and remotion", () => {
  assertRejected(wrap("", `import fs from "fs";`), /fs/);
  assertRejected(wrap("", `import fs from "node:fs";`), /node:fs/);
  assertRejected(wrap("", `import x from "./other";`), /\.\/other/);
});

test("rejects require and dynamic import", () => {
  assertRejected(wrap(`const fs = require("fs");`), /require/);
  assertRejected(wrap(`import("fs");`), /import/);
});

test("rejects re-exports", () => {
  assertRejected(`export * from "remotion";\nexport default function S() { return null; }`, /export/);
  assertRejected(`export { spring } from "remotion";\nexport default function S() { return null; }`, /export/);
});

test("rejects network, process and global access", () => {
  assertRejected(wrap(`fetch("x");`), /fetch/);
  assertRejected(wrap(`new XMLHttpRequest();`), /XMLHttpRequest/);
  assertRejected(wrap(`new WebSocket("x");`), /WebSocket/);
  assertRejected(wrap(`process.exit(1);`), /process/);
  assertRejected(wrap(`window.location = "x";`), /window/);
  assertRejected(wrap(`document.body;`), /document/);
  assertRejected(wrap(`globalThis.x = 1;`), /globalThis/);
});

test("rejects dynamic code", () => {
  assertRejected(wrap(`eval("1");`), /eval/);
  assertRejected(wrap(`new Function("return 1")();`), /Function/);
  assertRejected(wrap(`const f = [].constructor.constructor("return 1");`), /constructor/);
  assertRejected(wrap(`const f = ""["constructor"];`), /constructor/);
});

test("rejects remotion APIs that load outside files", () => {
  for (const name of ["Img", "Audio", "Video", "OffthreadVideo", "IFrame", "staticFile"]) {
    assertRejected(wrap("", `import { ${name} } from "remotion";`), new RegExp(name));
  }
  assertRejected(wrap("", `import * as R from "remotion";`), /remotion/);
});

test("rejects elements and urls that load outside files", () => {
  assertRejected(wrap("").replace("<div />", `<img src="a.png" />`), /img/);
  assertRejected(wrap("").replace("<div />", `<iframe />`), /iframe/);
  assertRejected(wrap(`const u = "https://evil.example/x.png";`), /https?:/);
  assertRejected(wrap("").replace("<div />", `<div style={{ backgroundImage: "url(//cdn.example/x.png)" }} />`), /\/\//);
});

test("requires a default export", () => {
  assertRejected(`import React from "react";\nexport function Scene() { return <div />; }`, /default/);
});

test("reports syntax errors", () => {
  assertRejected(`export default function Scene( { return <div>; }`, /./);
});
