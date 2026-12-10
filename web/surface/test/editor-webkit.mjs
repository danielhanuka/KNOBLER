// Real engine check: CodeMirror inside WKWebView, loading the built standalone
// page with its CSP. Needs macOS and `swift`; run after a build. Events are
// synthetic DOM events, so the system pasteboard and IME are not touched.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { createBundle, loadParts } from "../build.mjs";

function probe() {
  const utf8 = value => new TextEncoder().encode(value);
  const hex = bytes => Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
  const base64 = value => btoa(String.fromCharCode(...utf8(value)));
  const source = "﻿abc שלום def\r\nשורה שנייה with `git diff`\r\n";
  const editor = window.knoblerSurface.editor({ path: "notes/סיכום.md", content_base64: base64(source), project_id: "demo" });
  const view = editor.view();
  const out = { unedited: hex(editor.bytes()) === hex(utf8(source)) };
  const style = getComputedStyle(view.scrollDOM);
  out.styled = style.display;

  const press = (key, keyCode, shiftKey = false) => view.contentDOM.dispatchEvent(
    new KeyboardEvent("keydown", { key, code: key, keyCode, which: keyCode, shiftKey, bubbles: true, cancelable: true }));
  const caretX = () => {
    const range = view.state.selection.main;
    const box = view.coordsAtPos(range.head, range.assoc || 1);
    return box ? Math.round(box.left) : null;
  };

  // Visual caret movement: Right arrow from the start of the mixed line.
  // decodeFile keeps the BOM in the saved bytes and out of the LF view.
  const line = view.state.doc.line(1);
  view.dispatch({ selection: { anchor: 0 } });
  const walk = [{ head: 0, x: caretX() }];
  for (let step = 0; step < line.length; step++) {
    press("ArrowRight", 39);
    walk.push({ head: view.state.selection.main.head, x: caretX() });
  }
  out.walk = walk;
  out.lineLength = line.length;

  // Selection across the boundary is one logical range. Eight visual steps
  // cover "abc " and the Hebrew run.
  view.dispatch({ selection: { anchor: 0 } });
  for (let step = 0; step < 8; step++) press("ArrowRight", 39, true);
  const range = view.state.selection.main;
  out.selection = {
    from: range.from,
    to: range.to,
    text: view.state.sliceDoc(range.from, range.to),
  };

  // Copy: CodeMirror's own handler fills the event's DataTransfer.
  // The view has no BOM, so "c שלום d" is [2, 10).
  const clipboard = (type, text) => {
    const data = new DataTransfer();
    if (text !== undefined) data.setData("text/plain", text);
    const event = new ClipboardEvent(type, { clipboardData: data, bubbles: true, cancelable: true });
    view.contentDOM.dispatchEvent(event);
    return { text: event.clipboardData ? event.clipboardData.getData("text/plain") : "", hasData: event.clipboardData != null };
  };
  view.dispatch({ selection: { anchor: 2, head: 10 } });
  const copied = clipboard("copy");
  out.copied = hex(utf8(copied.text));
  out.copyExpected = hex(utf8("c שלום d"));
  out.copyHasData = copied.hasData;
  view.dispatch({ selection: { anchor: 0, head: view.state.doc.line(2).to } });
  out.copiedLines = clipboard("copy").text;

  // Paste text with CRLF and bidi controls at the end of line 1.
  view.dispatch({ selection: { anchor: view.state.doc.line(1).to } });
  clipboard("paste", " ⁧עוד⁩\r\nnew שורה");
  out.pasted = new TextDecoder("utf-8", { ignoreBOM: true }).decode(editor.bytes());
  out.pastedExpected = "﻿abc שלום def ⁧עוד⁩\r\nnew שורה\r\nשורה שנייה with `git diff`\r\n";
  editor.dispose();
  return JSON.stringify(out);
}

const directory = await mkdtemp(join(tmpdir(), "surface-editor-"));
try {
  const page = join(directory, "index.html");
  await writeFile(page, createBundle(await loadParts()).html);
  const run = spawnSync("swift", [fileURLToPath(new URL("./webkit.swift", import.meta.url)), page],
    { input: `(${probe})()`, encoding: "utf8", timeout: 90_000 });
  assert.equal(run.status, 0, run.stderr);
  const out = JSON.parse(run.stdout.trim().split("\n").at(-1));
  console.log(`caret walk (logical offset@x): ${out.walk.map(step => `${step.head}@${step.x}`).join(" ")}`);
  console.log(`selection: [${out.selection.from},${out.selection.to}) ${JSON.stringify(out.selection.text)}`);
  console.log(`copy hex: ${out.copied}`);
  console.log(`saved after paste: ${JSON.stringify(out.pasted)}`);

  assert.equal(out.unedited, true, "unedited BOM/CRLF file is byte-identical");
  assert.equal(out.styled, "flex", "CodeMirror styles apply under the page CSP");
  // "abc " is LTR; moving right through the Hebrew run walks its logical offsets backwards.
  const positions = out.walk.map(step => step.x);
  assert.ok(positions.every(position => position !== null), "every caret position has a layout box");
  assert.deepEqual(positions, [...positions].sort((a, b) => a - b), "ArrowRight never moves the caret left");
  const heads = out.walk.map(step => step.head);
  assert.ok(heads.some((head, index) => index && head < heads[index - 1]), "movement is visual across the RTL run");
  assert.equal(heads.at(-1), out.lineLength, "ArrowRight walks the whole mixed line");
  assert.deepEqual([out.selection.from, out.selection.to, out.selection.text], [0, 8, "abc שלום"], "shift-arrow selects one logical range");
  assert.equal(out.copyHasData, true, "the copy event exposed clipboardData");
  assert.equal(out.copied, out.copyExpected, "copied bytes are the logical slice");
  assert.equal(out.copiedLines, "abc שלום def\nשורה שנייה with `git diff`");
  assert.equal(out.pasted, out.pastedExpected, "CRLF paste keeps the file's terminators");
  console.log("T51 WKWebView: styles, visual caret, logical selection, copy bytes and CRLF paste pass");
} finally {
  await rm(directory, { recursive: true, force: true });
}
