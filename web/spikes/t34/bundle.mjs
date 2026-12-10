import { build } from "esbuild";
import { copyFile, mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { gzipSync } from "node:zlib";

await mkdir("dist", { recursive: true });
const result = await build({
  entryPoints: {
    cm: "cm.mjs",
    monaco: "monaco.mjs",
    "editor.worker": "node_modules/monaco-editor/esm/vs/editor/editor.worker.js"
  },
  bundle: true,
  format: "esm",
  minify: true,
  legalComments: "linked",
  loader: { ".ttf": "file" },
  outdir: "dist",
  metafile: true
});
for (const file of ["index.html", "run.mjs", "fixtures.json"]) {
  await copyFile(file, `dist/${file}`);
}
for (const file of Object.keys(result.metafile.outputs)) {
  const bytes = await readFile(file);
  console.log(`${file} ${bytes.length} bytes, gzip ${gzipSync(bytes).length} bytes`);
}

const lock = JSON.parse(await readFile("package-lock.json", "utf8"));
const notices = [];
for (const [directory, entry] of Object.entries(lock.packages)) {
  if (!directory || entry.dev) continue;
  const files = (await readdir(directory)).filter(name => /^(licen[sc]e|thirdpartynotices)(\.|$)/i.test(name));
  if (!files.length) throw new Error(`Missing license text in ${directory}`);
  for (const name of files) {
    notices.push(`${directory} @ ${entry.version} / ${name}\n${await readFile(`${directory}/${name}`, "utf8")}`);
  }
}
await writeFile("dist/THIRD-PARTY-NOTICES.txt", notices.join("\n\n"));
