// Checks AI-written scene code before it is bundled.
// This is a filter that catches the usual ways a scene could reach outside itself
// (files, network, globals, dynamic code). It is not a security sandbox.

import ts from "typescript";

const ALLOWED_MODULES = new Set(["react", "remotion"]);

// The app's own module for Lottie assets; allowed only when the library offers assets.
const ASET_MODULE = "./aset";
const ASET_PROPS = new Set(["id", "style", "loop", "playbackRate", "startFrom"]);
// The app's own module for actor drawings; allowed only when the scene has actors.
const AKTOR_MODULE = "./aktor";
const AKTOR_PROPS = new Set(["id", "ekspresi", "arah", "style"]);
const EKSPRESI = new Set(["biasa", "senang", "kaget", "serius", "sedih"]);
const ARAH = new Set(["kiri", "kanan"]);
const PLAYBACK_MIN = 0.25;
const PLAYBACK_MAX = 4;

// Remotion exports that load files or run code outside the scene.
const BLOCKED_REMOTION = new Set([
  "Img",
  "Audio",
  "Video",
  "OffthreadVideo",
  "IFrame",
  "Html5Audio",
  "Html5Video",
  "AnimatedImage",
  "staticFile",
  "delayRender",
  "continueRender",
]);

const BLOCKED_IDENTIFIERS = new Set([
  "fetch",
  "XMLHttpRequest",
  "WebSocket",
  "EventSource",
  "Worker",
  "SharedWorker",
  "importScripts",
  "process",
  "window",
  "document",
  "globalThis",
  "global",
  "self",
  "parent",
  "top",
  "eval",
  "Function",
  "require",
  "localStorage",
  "sessionStorage",
  "indexedDB",
]);

const BLOCKED_PROPERTIES = new Set(["constructor", "__proto__"]);

const BLOCKED_TAGS = new Set([
  "img",
  "iframe",
  "script",
  "video",
  "audio",
  "source",
  "link",
  "object",
  "embed",
  "image",
]);

const HTTP_URL = /https?:\/\/(?!www\.w3\.org\/)/i;
const CSS_PROTOCOL_RELATIVE_URL = /url\(\s*['"]?\s*\/\//i;
const STARTS_PROTOCOL_RELATIVE = /^\s*\/\//;

/** True when `node` is only a name (a.window, {window: 1}, <div window=...>), not a reference. */
function isPropertyNameOnly(node) {
  const p = node.parent;
  if (!p) return false;
  switch (p.kind) {
    case ts.SyntaxKind.PropertyAccessExpression:
      return p.name === node;
    case ts.SyntaxKind.PropertyAssignment:
    case ts.SyntaxKind.PropertyDeclaration:
    case ts.SyntaxKind.PropertySignature:
    case ts.SyntaxKind.MethodDeclaration:
    case ts.SyntaxKind.MethodSignature:
    case ts.SyntaxKind.EnumMember:
    case ts.SyntaxKind.JsxAttribute:
      return p.name === node;
    case ts.SyntaxKind.BindingElement:
      return p.propertyName === node;
    case ts.SyntaxKind.QualifiedName:
      return p.right === node;
    default:
      return false;
  }
}

function hasDefaultExport(sf) {
  return sf.statements.some((s) => {
    if (ts.isExportAssignment(s)) return !s.isExportEquals;
    if (ts.isExportDeclaration(s) && !s.moduleSpecifier && s.exportClause && ts.isNamedExports(s.exportClause)) {
      return s.exportClause.elements.some((e) => e.name.text === "default");
    }
    const mods = ts.canHaveModifiers(s) ? ts.getModifiers(s) : undefined;
    return (
      !!mods &&
      mods.some((m) => m.kind === ts.SyntaxKind.ExportKeyword) &&
      mods.some((m) => m.kind === ts.SyntaxKind.DefaultKeyword)
    );
  });
}

/** The literal string of a JSX attribute (`id="x"` or `id={"x"}`), else null. */
function literalAttribute(attr) {
  const init = attr.initializer;
  if (!init) return null;
  if (ts.isStringLiteral(init)) return init.text;
  if (ts.isJsxExpression(init) && init.expression && ts.isStringLiteralLike(init.expression)) {
    return init.expression.text;
  }
  return null;
}

/** The number of a JSX attribute written as `{1.5}`, else null. */
function numberAttribute(attr) {
  const e = attr.initializer && ts.isJsxExpression(attr.initializer) ? attr.initializer.expression : null;
  return e && ts.isNumericLiteral(e) ? Number(e.text) : null;
}

/** Checks one <Aset .../> element; returns problems as [node, text] pairs. */
function checkAsetElement(node, assetIds) {
  const problems = [];
  let id = null;
  for (const prop of node.attributes.properties) {
    if (ts.isJsxSpreadAttribute(prop)) {
      problems.push([prop, `Atribut spread (...) tidak boleh dipakai di <Aset>.`]);
      continue;
    }
    const name = prop.name.getText();
    if (!ASET_PROPS.has(name)) {
      problems.push([prop, `Atribut "${name}" tidak dikenal di <Aset>. Yang boleh: ${[...ASET_PROPS].join(", ")}.`]);
    } else if (name === "id") {
      id = literalAttribute(prop);
    } else if (name === "playbackRate") {
      const n = numberAttribute(prop);
      if (n === null || n < PLAYBACK_MIN || n > PLAYBACK_MAX) {
        problems.push([prop, `playbackRate harus angka antara ${PLAYBACK_MIN} dan ${PLAYBACK_MAX}.`]);
      }
    }
  }
  if (id === null) {
    problems.push([node, `id aset harus ditulis langsung, misalnya <Aset id="a1b2c3d4e5f6" />.`]);
  } else if (!assetIds.has(id)) {
    problems.push([node, `Aset "${id}" tidak ada di pustaka. Pakai id dari daftar aset saja.`]);
  }
  return problems;
}

/** Checks one <Aktor .../> element; returns problems as [node, text] pairs. */
function checkAktorElement(node, actorIds) {
  const problems = [];
  let id = null;
  for (const prop of node.attributes.properties) {
    if (ts.isJsxSpreadAttribute(prop)) {
      problems.push([prop, `Atribut spread (...) tidak boleh dipakai di <Aktor>.`]);
      continue;
    }
    const name = prop.name.getText();
    if (!AKTOR_PROPS.has(name)) {
      problems.push([prop, `Atribut "${name}" tidak dikenal di <Aktor>. Yang boleh: ${[...AKTOR_PROPS].join(", ")}. Mulut bergerak sendiri.`]);
    } else if (name === "id") {
      id = literalAttribute(prop);
    } else if (name === "ekspresi" && !EKSPRESI.has(literalAttribute(prop))) {
      problems.push([prop, `ekspresi harus salah satu dari: ${[...EKSPRESI].join(", ")}.`]);
    } else if (name === "arah" && !ARAH.has(literalAttribute(prop))) {
      problems.push([prop, `arah harus "kiri" atau "kanan".`]);
    }
  }
  if (id === null) {
    problems.push([node, `id aktor harus ditulis langsung, misalnya <Aktor id="raka" />.`]);
  } else if (!actorIds.has(id)) {
    problems.push([node, `Aktor "${id}" tidak ada. Pakai id dari daftar aktor saja.`]);
  }
  return problems;
}

/** True for `import { Name } from "..."` with exactly that one named import. */
function importsOnly(node, name) {
  const clause = node.importClause;
  const bindings = clause?.namedBindings;
  return (
    !!clause &&
    !clause.name &&
    !clause.isTypeOnly &&
    !!bindings &&
    ts.isNamedImports(bindings) &&
    bindings.elements.length === 1 &&
    !bindings.elements[0].propertyName &&
    bindings.elements[0].name.text === name
  );
}

function isAsetTag(node) {
  return (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) && node.tagName.getText() === "Aset";
}

/** Ids of the assets a scene places with <Aset id="..."/>, in order, each once. */
export function usedAssetIds(source) {
  const sf = ts.createSourceFile("Scene.tsx", source, ts.ScriptTarget.ES2020, true, ts.ScriptKind.TSX);
  const ids = [];
  const visit = (node) => {
    if (isAsetTag(node)) {
      for (const prop of node.attributes.properties) {
        if (ts.isJsxAttribute(prop) && prop.name.getText() === "id") {
          const id = literalAttribute(prop);
          if (id !== null && !ids.includes(id)) ids.push(id);
        }
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return ids;
}

/**
 * Returns a list of problems in Indonesian; an empty list means the scene may be bundled.
 * `assetIds` are the Lottie assets the scene may place with `<Aset id="..."/>` from "./aset".
 * `actorIds` are the actors it may place with `<Aktor id="..."/>` from "./aktor".
 */
export function validateScene(source, { assetIds = [], actorIds = [] } = {}) {
  const assets = new Set(assetIds);
  const actors = new Set(actorIds);
  const transpiled = ts.transpileModule(source, {
    fileName: "Scene.tsx",
    reportDiagnostics: true,
    compilerOptions: {
      jsx: ts.JsxEmit.ReactJSX,
      target: ts.ScriptTarget.ES2020,
      module: ts.ModuleKind.ESNext,
    },
  });
  const syntax = (transpiled.diagnostics ?? []).filter((d) => d.category === ts.DiagnosticCategory.Error);
  if (syntax.length > 0) {
    return syntax.map((d) => {
      const line = d.file && d.start !== undefined ? d.file.getLineAndCharacterOfPosition(d.start).line + 1 : 0;
      return `Kode tidak valid${line ? ` (baris ${line})` : ""}: ${ts.flattenDiagnosticMessageText(d.messageText, " ")}`;
    });
  }

  const sf = ts.createSourceFile("Scene.tsx", source, ts.ScriptTarget.ES2020, true, ts.ScriptKind.TSX);
  const problems = [];
  const report = (node, text) => {
    const line = sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1;
    problems.push(`Baris ${line}: ${text}`);
  };

  const checkText = (node, text) => {
    if (HTTP_URL.test(text) || CSS_PROTOCOL_RELATIVE_URL.test(text) || STARTS_PROTOCOL_RELATIVE.test(text)) {
      report(node, `URL luar tidak boleh dipakai: "${text.slice(0, 60)}"`);
    }
  };

  const visit = (node) => {
    switch (node.kind) {
      case ts.SyntaxKind.ImportDeclaration: {
        const module = node.moduleSpecifier.text;
        if (module === ASET_MODULE) {
          if (assets.size === 0) {
            report(node, `Impor dari "${ASET_MODULE}" tidak boleh karena pustaka aset kosong.`);
          } else if (!importsOnly(node, "Aset")) {
            report(node, `Dari "${ASET_MODULE}" hanya boleh: import { Aset } from "${ASET_MODULE}";`);
          }
          return;
        }
        if (module === AKTOR_MODULE) {
          if (actors.size === 0) {
            report(node, `Impor dari "${AKTOR_MODULE}" tidak boleh karena adegan ini tidak punya aktor.`);
          } else if (!importsOnly(node, "Aktor")) {
            report(node, `Dari "${AKTOR_MODULE}" hanya boleh: import { Aktor } from "${AKTOR_MODULE}";`);
          }
          return;
        }
        if (!ALLOWED_MODULES.has(module)) {
          const extra = [assets.size > 0 ? ASET_MODULE : null, actors.size > 0 ? AKTOR_MODULE : null].filter(Boolean);
          const allowed = extra.length > 0 ? `react, remotion, dan ${extra.join(", ")}` : "react dan remotion";
          report(node, `Impor dari "${module}" tidak boleh. Hanya ${allowed}.`);
        } else if (module === "remotion" && node.importClause?.namedBindings) {
          const bindings = node.importClause.namedBindings;
          if (ts.isNamespaceImport(bindings)) {
            report(node, `Impor namespace dari "remotion" tidak boleh. Sebutkan nama yang dipakai.`);
          } else {
            for (const el of bindings.elements) {
              const name = (el.propertyName ?? el.name).text;
              if (BLOCKED_REMOTION.has(name)) report(el, `"${name}" dari remotion tidak boleh dipakai.`);
            }
          }
        }
        return; // the module specifier string needs no further checks
      }
      case ts.SyntaxKind.ImportEqualsDeclaration:
        report(node, `"import = require" tidak boleh dipakai.`);
        return;
      case ts.SyntaxKind.ExportDeclaration:
        if (node.moduleSpecifier) {
          report(node, `"export ... from" tidak boleh dipakai.`);
          return;
        }
        break;
      case ts.SyntaxKind.CallExpression:
        if (node.expression.kind === ts.SyntaxKind.ImportKeyword) {
          report(node, `import() dinamis tidak boleh dipakai.`);
        }
        break;
      case ts.SyntaxKind.Identifier:
        if (BLOCKED_IDENTIFIERS.has(node.text) && !isPropertyNameOnly(node)) {
          report(node, `"${node.text}" tidak boleh dipakai.`);
        }
        break;
      case ts.SyntaxKind.PropertyAccessExpression:
        if (BLOCKED_PROPERTIES.has(node.name.text)) {
          report(node, `Akses ke "${node.name.text}" tidak boleh dipakai.`);
        }
        break;
      case ts.SyntaxKind.ElementAccessExpression:
        if (ts.isStringLiteralLike(node.argumentExpression) && BLOCKED_PROPERTIES.has(node.argumentExpression.text)) {
          report(node, `Akses ke "${node.argumentExpression.text}" tidak boleh dipakai.`);
        }
        break;
      case ts.SyntaxKind.JsxOpeningElement:
      case ts.SyntaxKind.JsxSelfClosingElement: {
        const tag = node.tagName.getText(sf);
        if (BLOCKED_TAGS.has(tag)) report(node, `Elemen <${tag}> tidak boleh dipakai.`);
        if (tag === "Aset") for (const [n, text] of checkAsetElement(node, assets)) report(n, text);
        if (tag === "Aktor" && actors.size > 0) {
          for (const [n, text] of checkAktorElement(node, actors)) report(n, text);
        }
        break;
      }
      case ts.SyntaxKind.StringLiteral:
      case ts.SyntaxKind.NoSubstitutionTemplateLiteral:
      case ts.SyntaxKind.TemplateHead:
      case ts.SyntaxKind.TemplateMiddle:
      case ts.SyntaxKind.TemplateTail:
        checkText(node, node.text);
        break;
      default:
        break;
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);

  if (!hasDefaultExport(sf)) {
    problems.push("Tidak ada default export. Adegan harus berupa `export default function Scene()`.");
  }
  return problems;
}

/**
 * Checks an actor drawing (the component placed with <Aktor>): the same rules as a scene,
 * without the app's own modules.
 */
export function validateActor(source) {
  return validateScene(source).map((p) =>
    p.startsWith("Tidak ada default export")
      ? "Tidak ada default export. Gambar tokoh harus berupa `export default function Aktor(props)`."
      : p,
  );
}
