import assert from "node:assert/strict";
import { test } from "node:test";
import { validateActor, validateScene } from "./validate.mjs";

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

function assertRejectedWith(source, opts, pattern) {
  const errors = validateScene(source, opts);
  assert.ok(errors.length > 0, "expected the scene to be rejected");
  assert.ok(errors.some((e) => pattern.test(e)), `no error matched ${pattern}: ${JSON.stringify(errors)}`);
}

test("the old ./aset module and lottie packages cannot be imported", () => {
  assertRejectedWith(`import { Aset } from "./aset";\n${GOOD}`, {}, /"\.\/aset" tidak boleh/);
  assertRejectedWith(`import { Lottie } from "@remotion/lottie";\n${GOOD}`, {}, /@remotion\/lottie/);
  assertRejectedWith(`import lottie from "lottie-web";\n${GOOD}`, {}, /lottie-web/);
});

// --- Actors through ./aktor ---

const AKTOR_OPTS = { actorIds: ["raka", "sari-2"] };
const aktorScene = (jsx, imports = `import { Aktor } from "./aktor";`) =>
  `import React from "react";\nimport { AbsoluteFill } from "remotion";\n${imports}\n` +
  `export default function Scene() {\n  return <AbsoluteFill>${jsx}</AbsoluteFill>;\n}\n`;

test("aktor with a known id and allowed props passes", () => {
  const src = aktorScene(
    `<Aktor id="raka" ekspresi="senang" arah="kiri" style={{ position: "absolute", left: 40, width: 300, height: 500 }} />` +
      `<Aktor id={"sari-2"} />`,
  );
  assert.deepEqual(validateScene(src, AKTOR_OPTS), []);
});

test("aktor needs a known, literal id", () => {
  assertRejectedWith(aktorScene(`<Aktor id="budi" />`), AKTOR_OPTS, /Aktor "budi" tidak ada/);
  assertRejectedWith(aktorScene(`<Aktor id={who} />`), AKTOR_OPTS, /id aktor harus ditulis langsung/);
});

test("aktor props are limited; the mouth is not set by the scene", () => {
  assertRejectedWith(aktorScene(`<Aktor id="raka" bicara />`), AKTOR_OPTS, /"bicara"/);
  assertRejectedWith(aktorScene(`<Aktor id="raka" ekspresi="marah" />`), AKTOR_OPTS, /ekspresi/);
  assertRejectedWith(aktorScene(`<Aktor id="raka" arah="atas" />`), AKTOR_OPTS, /arah/);
  assertRejectedWith(aktorScene(`<Aktor {...p} id="raka" />`), AKTOR_OPTS, /spread/);
});

test("./aktor needs actors and only the named Aktor import", () => {
  assertRejectedWith(aktorScene(`<Aktor id="raka" />`), {}, /tidak punya aktor/);
  assertRejectedWith(aktorScene("", `import Aktor from "./aktor";`), AKTOR_OPTS, /\{ Aktor \}/);
  assertRejectedWith(aktorScene("", `import { Aktor as A } from "./aktor";`), AKTOR_OPTS, /\{ Aktor \}/);
});

test("an actor drawing follows the scene rules and cannot use the app modules", () => {
  const drawing =
    `import React from "react";\nimport { useCurrentFrame } from "remotion";\n` +
    `export default function Aktor(props: { bicara?: boolean }) {\n  const f = useCurrentFrame();\n` +
    `  return <svg width="100%" height="100%" viewBox="0 0 100 200"><ellipse cx="50" cy="60" rx="10" ry={props.bicara ? 2 + (f % 6) : 1} /></svg>;\n}\n`;
  assert.deepEqual(validateActor(drawing), []);
  assert.ok(validateActor(drawing.replace("export default ", "")).some((e) => /export default function Aktor/.test(e)));
  assert.ok(validateActor(`import { Aktor } from "./aktor";\n${drawing}`).some((e) => /tidak punya aktor/.test(e)));
  assert.ok(validateActor(drawing.replace("<ellipse", "<image href=\"x\" /><ellipse")).some((e) => /<image>/.test(e)));
});

const SCENE_3D = `
import React from "react";
import { Color } from "three";
import { Adegan3D, Gedung, Tanah, Muncul } from "./dunia3d";
import { useCurrentFrame, interpolate } from "remotion";

export default function Scene() {
  const frame = useCurrentFrame();
  const warna = new Color("#9ab");
  return (
    <Adegan3D kamera={[{ frame: 0, posisi: [100, 60, 100], lihat: [0, 20, 0] }]} langit="senja">
      <Tanah />
      <Muncul mulai={0}>
        <Gedung posisi={[0, 0, 0]} tinggi={interpolate(frame, [0, 30], [10, 80])} warna={warna.getStyle()} />
      </Muncul>
    </Adegan3D>
  );
}
`;

test("a 3D scene with the app kit and named three imports passes", () => {
  assert.deepEqual(validateScene(SCENE_3D, { wajib3D: true }), []);
});

test("the video step requires <Adegan3D>", () => {
  const errors = validateScene(GOOD, { wajib3D: true });
  assert.ok(errors.some((e) => /Adegan3D/.test(e)), JSON.stringify(errors));
  assert.deepEqual(validateScene(GOOD), [], "other callers don't require it");
});

test("three loaders, renderers and namespace imports are refused", () => {
  for (const name of ["TextureLoader", "WebGLRenderer", "FileLoader", "Cache", "WebGLRenderTarget"]) {
    const errors = validateScene(SCENE_3D.replace("import { Color }", `import { Color, ${name} }`));
    assert.ok(errors.some((e) => e.includes(name)), `${name}: ${JSON.stringify(errors)}`);
  }
  for (const line of ['import * as THREE from "three";', 'import THREE from "three";', 'import * as D from "./dunia3d";']) {
    const errors = validateScene(SCENE_3D.replace('import { Color } from "three";', line));
    assert.ok(errors.length > 0, line);
  }
});

test("fiber and @remotion/three cannot be imported directly", () => {
  for (const mod of ["@react-three/fiber", "@remotion/three", "three/examples/jsm/loaders/GLTFLoader"]) {
    assertRejected(SCENE_3D.replace('from "three"', `from "${mod}"`), /tidak boleh|Impor/i);
  }
});

test("an actor drawing cannot use the 3D kit", () => {
  const errors = validateActor(SCENE_3D);
  assert.ok(errors.length > 0);
});
