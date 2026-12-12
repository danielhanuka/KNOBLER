import { mkdir, writeFile } from "node:fs/promises";
import { dirname } from "node:path";
import { createBundle, loadParts } from "../../../web/surface/build.mjs";

const output = process.argv[2];
if (!output) throw new Error("Expected the path to the app's Surface Kit index.html");

const { html } = createBundle(await loadParts());
await mkdir(dirname(output), { recursive: true });
await writeFile(output, html);
