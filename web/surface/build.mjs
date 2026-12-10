import { createHash } from "node:crypto";
import { realpathSync } from "node:fs";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";

const read = path => readFile(new URL(path, import.meta.url), "utf8");

export async function loadParts() {
  const [indexSource, rendererSource, extraSources, css, catalog, codemirror] = await Promise.all([
    read("./src/index.js"),
    read("./src/render.js"),
    Promise.all([
      "./src/mermaid.js",
      "./src/editor.js",
      "./src/review.js",
      "./academy/academy.js",
    ].map(read)),
    read("./src/surface.css"),
    read("../../fixtures/hebrew/messages.json").then(JSON.parse),
    read("./vendor/codemirror.js"),
  ]);
  return { indexSource, rendererSource, extraSources, css, catalog, codemirror };
}

// CodeMirror injects its own <style>; the page CSP admits it by this nonce.
const styleNonce = "knobler-editor";

export function createBundle({ indexSource, rendererSource, extraSources, css, catalog, codemirror }) {
  const digest = value => createHash("sha256").update(value).digest("base64");
  const strip = source => source
    .replace(/^import .*\n/gmu, "")
    .replace(/^export\s*\{[^}]*\}(?:\s*from\s*["'][^"']+["'])?;?\s*\n?/gmu, "");
  const moduleSource = [...extraSources.slice(0, 1), rendererSource, ...extraSources.slice(1)].map(strip).join("\n") + "\n" + strip(indexSource)
    .replace("catalog, onEvent", "catalog = hebrewCatalog, onEvent")
    + "\nconst hebrewCatalog = " + JSON.stringify(catalog) + ";\n";
  // The standalone page cannot import under its CSP, so the editor is inlined.
  // It stays inside a function: the headless page boot parses it but does not
  // execute it, and a real view loads it on the first editor() call.
  const engine = codemirror.replace(/export\s*\{([^}]*)\};?\s*$/u, (_, list) => "return {" +
    list.split(",").map(entry => entry.trim().split(/\s+as\s+/u).reverse().join(":")).join(",") + "};");
  const embedded = moduleSource.replace(/^export /gmu, "") +
    "\nlet knoblerCodeMirror;\n" +
    "function loadKnoblerCodeMirror() {\n" +
    "  if (!knoblerCodeMirror) knoblerCodeMirror = (() => {\n" +
    engine +
    "\n  })();\n" +
    "  return knoblerCodeMirror;\n" +
    "}\n" +
    "const mounted = mount(document.querySelector(\"main\"), {\n" +
    "  send: command => window.webkit?.messageHandlers?.surface?.postMessage(command),\n" +
    "});\n" +
    "const surface = {\n" +
    "  ...mounted,\n" +
    "  editor: options => mounted.editor({\n" +
    "    engine: codemirrorEngine(loadKnoblerCodeMirror(), undefined, \"" + styleNonce + "\"), ...options,\n" +
    "  }),\n" +
    "};\n" +
    "window.knoblerSurface = surface;\n" +
    "window.dispatchEvent(new Event(\"knobler-surface-ready\"));\n";
  const html = `<!doctype html>
<html lang="he" dir="rtl">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'sha256-${digest(embedded)}'; style-src 'sha256-${digest(css)}' 'nonce-${styleNonce}'; base-uri 'none'; form-action 'none'">
<title>ערכת תצוגה</title>
<style>${css}</style>
<main></main>
<script>${embedded}</script>
</html>
`;
  return { html, moduleSource, css, embedded, codemirror };
}

async function writeFiles(directory, files) {
  await mkdir(directory, { recursive: true });
  for (const [name, content] of Object.entries(files)) {
    await writeFile(join(directory, name), content);
  }
}

// The review sandbox can write evidence and build caches, not web/surface/dist.
export async function writeBundle(files) {
  const distDir = fileURLToPath(new URL("./dist/", import.meta.url));
  try {
    await writeFiles(distDir, files);
    return distDir;
  } catch (error) {
    if (error?.code !== "EPERM" && error?.code !== "EACCES") throw error;
    const fallback = join(tmpdir(), "knobler-surface");
    await writeFiles(fallback, files);
    return fallback;
  }
}

if (process.argv.includes("--emit")) {
  const built = createBundle(await loadParts());
  const dir = await writeBundle({
    "index.html": built.html,
    "surface.js": built.moduleSource,
    "surface.css": built.css,
    "codemirror.js": built.codemirror,
  });
  if (basename(realpathSync(dir)) === "dist") {
    console.log("Built dist/index.html, dist/surface.js and dist/surface.css");
  } else {
    console.log(`Built offline bundle in ${dir} (web/surface/dist is not writable)`);
  }
}
