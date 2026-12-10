import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { basename, join } from "node:path";
import { createBundle, loadParts, writeBundle } from "../build.mjs";

const [{ fixtures }, { html }] = await Promise.all([
  readFile(new URL("../../../fixtures/hebrew/corpus.json", import.meta.url), "utf8").then(JSON.parse),
  loadParts().then(createBundle),
]);
const script = `
const fixtures = ${JSON.stringify(fixtures.filter(fixture => fixture.surface !== "terminal"))};
const root = document.querySelector("main");
const picker = document.querySelector("select");
const output = document.querySelector("output");
for (const fixture of fixtures) picker.add(new Option(fixture.id));
function render() {
  window.knoblerSurface.render([fixtures[picker.selectedIndex]]);
  output.textContent = "";
}
picker.addEventListener("change", render);
document.querySelector("button").addEventListener("click", () => {
  const range = document.createRange();
  range.selectNodeContents(root);
  getSelection().removeAllRanges();
  getSelection().addRange(range);
});
document.querySelector("textarea").addEventListener("paste", event => {
  event.preventDefault();
  const text = event.clipboardData.getData("text/plain");
  const bytes = Array.from(new TextEncoder().encode(text),
    byte => byte.toString(16).padStart(2, "0")).join("");
  output.textContent = bytes === fixtures[picker.selectedIndex].copy_utf8_hex
    ? "הועתק בהצלחה" : "תוכן הלוח שונה מהמקור";
});
render();
`;
const hash = createHash("sha256").update(script).digest("base64");
const page = html.replace("; style-src", ` 'sha256-${hash}'; style-src`) + `
<p><label>דוגמה <select></select></label> <button>בחירת הטקסט</button></p>
<p><label>הדבקה לבדיקה <textarea></textarea></label> <output aria-live="polite"></output></p>
<script>${script}</script>
`;
const dir = await writeBundle({ "clipboard.html": page });
console.log(`Built ${join(dir, "clipboard.html")} (${basename(dir) === "dist" ? "dist" : "temp; dist is not writable"})`);
