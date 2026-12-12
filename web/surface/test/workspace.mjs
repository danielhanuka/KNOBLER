// T51: editor logical bytes, Mermaid, and reviewable agent diff. Headless:
// the engine is a string holder because layout and caret behaviour belong to
// the device tests (T92); CodeMirror is loaded without layout and EditorState
// round-trips mixed text.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { fileURLToPath, pathToFileURL } from "node:url";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { writeFile, rm } from "node:fs/promises";
import { createBundle, loadParts } from "../build.mjs";
import { createHost, copiedText } from "./dom.mjs";

const parts = await loadParts();
const built = createBundle(parts);
const file = join(tmpdir(), `knobler-surface-t51-${process.pid}.mjs`);
await writeFile(file, built.moduleSource);
const kit = await import(pathToFileURL(file).href);
await rm(file, { force: true });

const utf8 = value => new TextEncoder().encode(value);
const hex = bytes => Buffer.from(bytes).toString("hex");
const fakeEngine = {
  create(_parent, doc) {
    let text = doc;
    return { getText: () => text, setText: value => { text = value; }, destroy() {} };
  },
};
const walk = (node, visit) => {
  for (const child of node.childNodes) {
    if (child.nodeType === 1) { visit(child); walk(child, visit); }
  }
};
const find = (root, predicate) => {
  const found = [];
  walk(root, node => { if (predicate(node)) found.push(node); });
  return found;
};
const click = node => node.dispatchEvent({ type: "click" });

// ---- editor: logical bytes ------------------------------------------------
const mixed = "# סיכום\r\nשלום world — `git diff`\r\nשורה אחרונה\r\n";
{
  const host = createHost();
  const sent = [];
  const api = kit.mount(host.main, { send: command => sent.push(command) });
  const mixedBytes = utf8(mixed);
  const editor = api.editor({ path: "notes/סיכום.md", bytes: mixedBytes, engine: fakeEngine, project_id: "demo", expected_rev: 7 });
  assert.equal(editor.text(), "# סיכום\nשלום world — `git diff`\nשורה אחרונה\n", "engine sees LF only");
  assert.equal(hex(editor.bytes()), hex(mixedBytes), "unedited save is byte-identical (CRLF kept)");
  const saved = editor.save();
  assert.equal(hex(saved.bytes), hex(mixedBytes));
  const roundTrip = kit.fromBase64(sent[0].params.content_base64);
  assert.equal(hex(roundTrip), hex(mixedBytes), "KCP payload carries the exact bytes");
  assert.equal(sent[0].method, "workspace.file.write");
  assert.deepEqual([sent[0].params.project_id, sent[0].params.expected_rev, sent[0].params.path, sent[0].params.schema],
    ["demo", 7, "notes/סיכום.md", "0.0"]);
  assert.match(sent[0].params.op_id, /\S/u);

  // An edit inside one line leaves every other terminator alone.
  const edits = [["עברית ", "mid-word Hebrew insert"], ["aא‫b", "bidi control survives"], ["😀", "astral character"]];
  for (const [insert] of edits) {
    const engineText = editor.text().replace("world", `world${insert}`);
    editor.dispose();
    const next = api.editor({ path: "p", bytes: mixedBytes, engine: { create: () => ({ getText: () => engineText, setText() {}, destroy() {} }) }, project_id: "demo" });
    assert.equal(hex(next.bytes()), hex(utf8(mixed.replace("world", `world${insert}`))), `edit ${JSON.stringify(insert)}`);
    next.dispose();
  }
}

for (const [name, source] of Object.entries({
  bom: "﻿שלום\n",
  "mixed endings": "a\nb\r\nc\rd",
  "no trailing newline": "שלום world",
  empty: "",
  "blank lines": "\n\n\r\n",
  "lone CR": "א\rב\r",
})) {
  const bytes = utf8(source);
  const decoded = kit.decodeFile(bytes);
  assert.equal(hex(kit.encodeFile(decoded, decoded.view)), hex(bytes), `round trip: ${name}`);
}

// End-of-file edits must move a terminator to the preceding view line, or
// remove it from the new last line, without flattening mixed-language bytes.
for (const [name, source, view, expected] of [
  ["append line to single-line Hebrew no-EOL", "שלום", "שלום\nעולם", "שלום\nעולם"],
  ["append line to CRLF file without trailing EOL", "a\r\nb", "a\nb\nc", "a\r\nb\r\nc"],
  ["add trailing newline to no-EOL file", "שלום", "שלום\n", "שלום\n"],
  ["remove trailing CRLF", "a\r\nb\r\n", "a\nb", "a\r\nb"],
  ["delete last line of no-EOL CRLF file", "a\r\nb\r\nc", "a\nb", "a\r\nb"],
  ["prepend blank line to empty file", "", "\nשלום", "\nשלום"],
  ["delete last two lines of LF file", "a\nb\nc", "a", "a"],
  ["split mixed Hebrew/English line", "שלום world", "שלום\nworld", "שלום\nworld"],
]) {
  const original = kit.decodeFile(utf8(source));
  const actual = new TextDecoder().decode(kit.encodeFile(original, view));
  assert.equal(actual, expected, name);
}
{
  const host = createHost();
  const sent = [];
  const api = kit.mount(host.main, { send: command => sent.push(command) });
  const editor = api.editor({
    path: "hebrew.txt", bytes: utf8("שלום"), project_id: "demo",
    engine: { create: () => ({ getText: () => "שלום\nעולם", setText() {}, destroy() {} }) },
  });
  const saved = editor.save();
  assert.equal(new TextDecoder().decode(saved.bytes), "שלום\nעולם");
  assert.equal(new TextDecoder().decode(kit.fromBase64(sent[0].params.content_base64)), "שלום\nעולם",
    "the save command carries the edited logical bytes");
  editor.dispose();
}

{
  const original = kit.decodeFile(utf8("a\r\nb\nc\r\nd\r\n"));
  const edited = kit.encodeFile(original, "a\nX\nY\nc\nd\n");
  assert.equal(new TextDecoder().decode(edited), "a\r\nX\r\nY\r\nc\r\nd\r\n", "new lines use the dominant terminator, untouched lines keep theirs");
  const bom = kit.decodeFile(utf8("﻿א\n"));
  assert.equal(hex(kit.encodeFile(bom, "אב\n")), hex(utf8("﻿אב\n")), "BOM kept after an edit");
  assert.throws(() => kit.decodeFile(Uint8Array.of(0xff, 0xfe, 0x41)), "invalid UTF-8 is refused, never rewritten");
}

// The vendored editor loads offline and exposes what the adapter uses.
{
  const vendor = join(tmpdir(), `knobler-cm-${process.pid}.mjs`);
  await writeFile(vendor, parts.codemirror);
  const cm = await import(pathToFileURL(vendor).href);
  await rm(vendor, { force: true });
  for (const name of ["EditorView", "EditorState", "drawSelection", "keymap", "history", "defaultKeymap", "historyKeymap"]) {
    assert.ok(cm[name], `codemirror exports ${name}`);
  }
  assert.equal(typeof kit.codemirrorEngine(cm).create, "function");
  const logical = "# סיכום\nשלום עולם 😀 \u202aX\n";
  const state = cm.EditorState.create({ doc: logical });
  assert.equal(state.doc.toString(), logical, "CodeMirror keeps mixed Hebrew, emoji and bidi controls");
  const manifest = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8"));
  assert.equal(manifest.exports["./codemirror.js"], "./dist/codemirror.js", "hosts can import the vendored editor");
  const urls = [...new Set(parts.codemirror.match(/https?:\/\/[^"'`) ]+/gu) ?? [])];
  assert.deepEqual(urls, ["http://www.w3.org/2000/svg"], "only the SVG namespace string, no remote fetch");
  assert.doesNotMatch(parts.codemirror, /\b(?:fetch|XMLHttpRequest|WebSocket|sendBeacon)\b/u, "editor bundle has no network API");
}

// ---- Markdown + Mermaid ---------------------------------------------------
{
  const host = createHost();
  const api = kit.mount(host.main, {});
  const source = "# תהליך\n```mermaid\ngraph LR\nA[תכנון] -->|אושר| B(Build)\nB --> C{בדיקה}\n```\nסוף\n";
  api.render([{ surface: "markdown", logical: source }]);
  const figures = find(host.main, node => node.localName === "figure");
  assert.equal(figures.length, 1, "diagram rendered");
  const items = find(figures[0], node => node.localName === "li").map(node => node.textContent);
  assert.deepEqual(items, ["תכנון ← אושר ← Build", "Build ← בדיקה"]);
  assert.equal(copiedText(host.main, range => range.selectNodeContents(host.main)), source.replace(/\n$/u, "\n"), "copy returns the Markdown source bytes");
  api.render([{ surface: "markdown", logical: "```mermaid\nsequenceDiagram\nA->>B: hi\n```\n" }]);
  assert.equal(find(host.main, node => node.localName === "figure").length, 0, "unsupported diagram stays source");
  assert.equal(find(host.main, node => node.localName === "pre").length, 1);
  api.render([{ surface: "markdown", logical: "```mermaid\ngraph TD\nA --> <script>x</script>\n```\n" }]);
  assert.equal(find(host.main, node => node.localName === "script").length, 0, "no active content from diagram source");
  const empty = "```mermaid\ngraph LR\n```\n";
  api.render([{ surface: "markdown", logical: empty }]);
  assert.equal(find(host.main, node => node.localName === "figure").length, 0, "an empty diagram stays source");
  assert.equal(copiedText(host.main, range => range.selectNodeContents(host.main)), empty);
}

// ---- reviewable diff ------------------------------------------------------
const fixture = JSON.parse(await readFile(new URL("./fixtures/agent-diff.json", import.meta.url), "utf8"));
const kcpCommands = [];
{
  const host = createHost();
  const sent = [];
  const api = kit.mount(host.main, { send: command => sent.push(command) });
  const review = api.review({ review: fixture, project_id: fixture.project_id, expected_rev: fixture.expected_rev });

  const groups = find(host.main, node => node.getAttribute("class") === "surface-review-group");
  assert.deepEqual(groups.map(group => group.dataset.step), ["s1", "s2"], "groups follow plan steps");
  const perGroup = groups.map(group => find(group, node => node.localName === "article").map(node => node.dataset.hunk));
  assert.deepEqual(perGroup, [["notes.md#0"], ["notes.md#1", "src.rs#0"]], "hunks grouped by producing step");
  assert.equal(fixture.hunks.length, 3);
  for (const group of groups) {
    const step = fixture.steps.find(item => item.id === group.dataset.step);
    const title = find(group, node => node.localName === "h3")[0];
    assert.equal(title.dir, "rtl", "review chrome remains RTL");
    assert.deepEqual(find(title, node => node.localName === "bdi").map(node => node.textContent),
      [step.id, step.title], "step id and title are isolated");
    const groupGate = find(group, node => node.getAttribute("class")?.includes("surface-gate"))[0];
    assert.deepEqual(find(groupGate, node => node.localName === "bdi").map(node => node.textContent),
      [step.gate.name], "gate name is isolated");
  }

  const panel = find(host.main, node => node.getAttribute("class") === "surface-gate-output")[0];
  assert.equal(panel.getAttribute("aria-label"), "פלט הבדיקה", "gate region has an accessible name");
  // Group link and every hunk link open the gate output that covered it.
  for (const group of groups) {
    const step = fixture.steps.find(item => item.id === group.dataset.step);
    const link = find(group, node => node.getAttribute("class")?.includes("surface-gate"))[0];
    click(link);
    assert.equal(panel.textContent, fixture.gate_outputs[step.gate.output_ref], `group ${step.id} opens its gate output`);
  }
  for (const hunk of fixture.hunks) {
    const article = find(host.main, node => node.dataset.hunk === hunk.id)[0];
    const link = find(article, node => node.getAttribute("class")?.includes("surface-gate"))[0];
    assert.ok(link, `${hunk.id}: has a gate link`);
    panel.replaceChildren();
    click(link);
    const step = fixture.steps.find(item => item.id === hunk.step_id);
    const expected = fixture.gate_outputs[hunk.gate_ref ?? step.gate.output_ref];
    assert.equal(panel.textContent, expected, `${hunk.id}: opens its linked gate output`);
    assert.notEqual(expected, "");
    assert.equal(copiedText(article, range => range.selectNodeContents(article)), hunk.diff,
      `${hunk.id}: copy returns the exact diff bytes`);
    assert.equal(copiedText(panel, range => range.selectNodeContents(panel)), expected,
      `${hunk.id}: copy returns the exact gate-output bytes`);
    assert.equal(sent.length, 0, "opening local output sends nothing");
  }

  // Diff text is shown unchanged.
  const article = find(host.main, node => node.dataset.hunk === "src.rs#0")[0];
  assert.equal(find(article, node => node.localName === "pre")[0].textContent, fixture.hunks[2].diff);

  // Decisions are KCP commands.
  const field = find(article, node => node.localName === "textarea")[0];
  field.value = "השתמשו ב-i18n, not a literal";
  const buttons = find(article, node => node.getAttribute("class")?.includes("surface-reject"));
  click(buttons[0]);
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0].params, {
    op_id: sent[0].params.op_id, project_id: "demo", expected_rev: 4, schema: "0.0",
    step: "s2", path: "src.rs", hunk_id: "src.rs#0", decision: "reject", comment: "השתמשו ב-i18n, not a literal",
  });
  assert.equal(sent[0].method, "step.review_decide");
  assert.equal(article.dataset.decision, "reject");
  click(find(article, node => node.getAttribute("class")?.includes("surface-accept"))[0]);
  assert.equal(sent[1].params.decision, "accept");
  click(find(article, node => node.getAttribute("class")?.includes("surface-comment"))[0]);
  assert.equal(sent[2].method, "step.review_comment");
  assert.notEqual(sent[0].params.op_id, sent[1].params.op_id, "each command has its own op_id");
  review.setRevision(5);
  review.decide("notes.md#0", "accept");
  assert.equal(sent[3].params.expected_rev, 5);
  assert.deepEqual(review.decisions(), { "src.rs#0": "accept", "notes.md#0": "accept" });
  assert.throws(() => review.decide("nope", "accept"), RangeError);
  kcpCommands.push(...sent);

  // Orphan hunks still emit valid commands; there is no null step placeholder.
  const orphan = createHost();
  const orphanSent = [];
  const orphanApi = kit.mount(orphan.main, { send: command => orphanSent.push(command) });
  const orphanReview = orphanApi.review({
    review: { steps: [], hunks: [{ ...fixture.hunks[0], step_id: undefined }], gate_outputs: {} },
    project_id: "demo", expected_rev: fixture.expected_rev,
  });
  orphanReview.decide(fixture.hunks[0].id, "reject", "return this hunk");
  assert.equal(orphanSent[0].method, "step.review_decide");
  assert.equal(Object.hasOwn(orphanSent[0].params, "step"), false);
  kcpCommands.push(orphanSent[0]);

  // A gate output that has not arrived is requested, then shown when delivered.
  const lazy = createHost();
  const lazySent = [];
  const lazyApi = kit.mount(lazy.main, { send: command => lazySent.push(command) });
  const lazyReview = lazyApi.review({
    review: { ...fixture, gate_outputs: {} }, project_id: "demo", expected_rev: fixture.expected_rev,
  });
  lazyReview.openGate("gate/s2/test");
  assert.equal(lazySent[0].method, "step.gate_output");
  assert.equal(lazySent[0].params.gate_ref, "gate/s2/test");
  kcpCommands.push(lazySent[0]);
  lazyReview.showGateOutput("gate/s2/test", "late output\n");
  const lazyPanel = find(lazy.main, node => node.getAttribute("class") === "surface-gate-output")[0];
  assert.equal(lazyPanel.textContent, "late output\n");
  assert.equal(copiedText(lazyPanel, range => range.selectNodeContents(lazyPanel)), "late output\n");
}

// Validate the actual emitted envelopes with the frozen schema and drive each
// through the reference mock's receive path. A configured accepted response
// proves validation and dispatch were reached, including the worker comment.
const repoRoot = fileURLToPath(new URL("../../../", import.meta.url));
const kcp = spawnSync("python3", ["-c", String.raw`
import json
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, sys.argv[1])
from scenario import DEFS, Scenario, matches

commands = json.load(sys.stdin)
for command in commands:
    assert matches(command, DEFS["Command"]), f"schema rejected {command}"
    fixture = {
        "initial_rev": command["params"]["expected_rev"],
        "initial_seq": 0,
        "steps": [{"command": command, "response": {"result": {"accepted": True}}}],
    }
    with tempfile.TemporaryDirectory(prefix="knobler-t51-kcp-") as directory:
        path = Path(directory) / "scenario.json"
        path.write_text(json.dumps(fixture, ensure_ascii=False), encoding="utf-8")
        scenario = Scenario(path)
        replies = []
        raw = json.dumps(command, ensure_ascii=False).encode("utf-8")
        scenario.receive(raw, replies.append)
    assert replies[0].get("result") == {"accepted": True}, replies
    print(f"{command['method']}: schema+dispatch pass")
print(f"KCP mock: {len(commands)} emitted commands accepted")
`, join(repoRoot, "tools", "kcp-mock")], {
  input: JSON.stringify(kcpCommands), encoding: "utf8",
});
assert.equal(kcp.status, 0, kcp.stderr || kcp.stdout);
assert.match(kcp.stdout, new RegExp(`KCP mock: ${kcpCommands.length} emitted commands accepted`, "u"));
process.stdout.write(kcp.stdout);

console.log("T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass");
