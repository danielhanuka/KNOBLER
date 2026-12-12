// Headless corpus snapshots and byte-exact copy checks. They do not launch a
// browser or require web/surface/dist to be writable. Safari versus desktop
// glyph order is T20 (`node web/surface/test/browsers.mjs`).

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { pathToFileURL } from "node:url";
import vm from "node:vm";
import { createBundle, loadParts, writeBundle } from "../build.mjs";
import {
  depths as depthsSource,
  explainThis as explainThisSource,
  mount as mountSource,
  mountLesson as mountLessonSource,
} from "../src/index.js";
import { copiedText, createHost, serialize } from "./dom.mjs";

const read = path => readFile(new URL(path, import.meta.url), "utf8");
const snapUrl = new URL("./corpus.snap.json", import.meta.url);
const controls = /[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u;

function hex(value) {
  return Buffer.from(value, "utf8").toString("hex");
}

function bidi(code) {
  if ((code >= 0x0300 && code <= 0x036F) || (code >= 0x0591 && code <= 0x05BD) ||
      code === 0x05BF || code === 0x05C1 || code === 0x05C2 || code === 0x05C4 ||
      code === 0x05C5 || code === 0x05C7 || (code >= 0x0610 && code <= 0x061A) ||
      (code >= 0x064B && code <= 0x065F) || code === 0x0670 ||
      (code >= 0x06D6 && code <= 0x06ED) || (code >= 0xFE00 && code <= 0xFE0F) ||
      code === 0xFB1E) return "NSM";
  if ((code >= 0x05BE && code <= 0x05C0) || code === 0x05C3 || code === 0x05C6 ||
      (code >= 0x05D0 && code <= 0x05F4) || (code >= 0xFB1D && code <= 0xFB4F)) return "R";
  if ((code >= 0x0600 && code <= 0x06FF) || (code >= 0x0750 && code <= 0x077F) ||
      (code >= 0x08A0 && code <= 0x08FF) || (code >= 0xFB50 && code <= 0xFDFF) ||
      (code >= 0xFE70 && code <= 0xFEFE)) return "AL";
  if ((code >= 0x0041 && code <= 0x005A) || (code >= 0x0061 && code <= 0x007A) ||
      (code >= 0x00C0 && code <= 0x00D6) || (code >= 0x00D8 && code <= 0x00F6) ||
      (code >= 0x00F8 && code <= 0x02B8)) return "L";
  return "ON";
}

function firstStrong(text) {
  for (const character of text) {
    const kind = bidi(character.codePointAt(0));
    if (kind === "R" || kind === "AL") return "rtl";
    if (kind === "L") return "ltr";
  }
  throw new Error(`no strong character in ${JSON.stringify(text)}`);
}

function splitLines(value) {
  const lines = value.split(/\r\n|\r|\n/u);
  if (lines.at(-1) === "" && (value.endsWith("\n") || value.endsWith("\r"))) lines.pop();
  return lines;
}

function corpusDirections(fixture) {
  if (fixture.surface === "code" || fixture.surface === "diff" || fixture.surface === "terminal") {
    return ["ltr"];
  }
  if (fixture.surface === "list") return splitLines(fixture.logical).map(firstStrong);
  if (fixture.surface === "table") {
    return splitLines(fixture.logical).flatMap(row => row.split("\t").map(firstStrong));
  }
  return [firstStrong(fixture.logical)];
}

function bootPage(embedded) {
  const host = createHost();
  const context = {
    window: host.window,
    document: host.document,
    TextEncoder,
    TextDecoder,
    btoa,
    atob,
    console,
    Event: class Event {
      constructor(type) { this.type = type; }
    },
  };
  vm.createContext(context);
  vm.runInContext(embedded, context);
  assert.equal(typeof host.window.knoblerSurface?.render, "function", "offline page did not mount");
  return { ...host, api: host.window.knoblerSurface };
}

function exercise(root, api, applicable, errors) {
  assert.equal(root.dir, "rtl", "Hebrew chrome direction");
  assert.equal(root.lang, "he", "Hebrew chrome language");
  assert.equal(root.className.includes("knobler-surface"), true, "surface root");
  const snapshots = {};
  for (const fixture of applicable) {
    api.render([fixture]);
    const blocks = [...root.querySelectorAll("p, li, pre, td")];
    const directions = blocks.map(block => block.dir === "auto" ? firstStrong(block.textContent) : block.dir);
    assert.deepEqual(directions, [fixture.direction].flat(2), fixture.id + ": direction");
    const extra = fixture.surface === "list" ? blocks.length : fixture.surface === "diff" ? 2 : 0;
    assert.equal(root.querySelectorAll("bdi").length, fixture.isolates.length + extra, fixture.id + ": isolates");
    for (const node of root.querySelectorAll("bdi, code")) {
      assert.equal(node.dir, "ltr", fixture.id + ": isolate direction");
    }
    if (fixture.surface === "code" || fixture.surface === "diff") {
      assert.equal(root.querySelector("pre").dir, "ltr", fixture.id + ": ltr block");
    }
    if (fixture.surface === "table") {
      const cells = [...root.querySelectorAll("td")];
      assert.equal(cells[0].textContent, fixture.logical.split("\t")[0], "first column stays first in the DOM");
      assert.equal(root.querySelector("table").getAttribute("dir"), null, "table inherits RTL chrome");
    }
    const bytes = Buffer.from(fixture.logical, "utf8");
    for (const span of fixture.isolates) {
      const text = bytes.subarray(span.start_utf8, span.end_utf8).toString("utf8");
      assert.equal([...root.querySelectorAll("bdi")].some(node => node.textContent === text), true,
        fixture.id + ": isolate text " + text);
    }
    assert.equal(controls.test(root.textContent), false, fixture.id + ": no bidi controls in the DOM");
    assert.equal(root.querySelectorAll("a, img, iframe, script, link").length, 0, fixture.id + ": no remote nodes");
    assert.equal(hex(copiedText(root, range => range.selectNodeContents(root))), fixture.copy_utf8_hex,
      fixture.id + ": copy");
    snapshots[fixture.id] = serialize(root.firstChild);
  }

  const markdown = "# בדיקה\r\n**ערך** עם `git diff`\r\n\r\n```js\r\n<sample>\r\n```\r\n";
  api.render([{ surface: "markdown", logical: markdown }]);
  assert.equal(root.querySelector("h1").textContent, "בדיקה", "Markdown heading");
  assert.equal(root.querySelector("h1").dir, "auto", "Markdown heading direction");
  assert.equal(root.querySelector("strong").textContent, "ערך", "Markdown emphasis");
  assert.equal(root.querySelector("code").dir, "ltr", "Markdown inline code");
  assert.equal(root.querySelector("pre").textContent, "<sample>\r\n", "Markdown literal code");
  assert.equal(hex(copiedText(root, range => range.selectNodeContents(root))), hex(markdown), "Markdown CRLF");
  snapshots["markdown-crlf"] = serialize(root.firstChild);

  const path = applicable.find(fixture => fixture.id === "path");
  api.render([path]);
  assert.equal(copiedText(root, range => {
    const paragraph = root.querySelector("p");
    range.setStart(paragraph.firstChild, 2);
    range.setEnd(paragraph.querySelector("bdi").firstChild, 7);
  }), "תח הקובץ (src/שלו", "Mixed-direction partial copy");

  api.render([]);
  for (const [kind, expected] of Object.entries(errors)) {
    api.receive({ error: { message: "Diagnostic", data: { kind } } });
    const alert = root.lastElementChild;
    assert.equal(alert.getAttribute("role"), "alert", kind);
    const paragraphs = [...alert.querySelectorAll("p")].map(node => node.textContent);
    assert.deepEqual(paragraphs, Object.values(expected), "Hebrew KCP error: " + kind);
    assert.equal(controls.test(alert.textContent), false, kind + ": no bidi controls");
  }
  const before = root.childNodes.length;
  api.receive({ error: { message: "Diagnostic", data: { kind: "not-a-kind" } } });
  const fallback = [...root.lastElementChild.querySelectorAll("p")].map(node => node.textContent);
  assert.deepEqual(fallback, Object.values(errors.invalid), "unknown error uses the Hebrew invalid text");
  assert.equal(root.childNodes.length, before + 1, "unknown error is shown");

  api.configure({ theme: "dark", textScale: 2, reducedMotion: true });
  assert.equal(root.dataset.theme, "dark", "host theme");
  assert.equal(root.dataset.reducedMotion, "true", "reduced motion");
  assert.equal(root.style.fontSize, "2em", "host text scale");
  assert.equal(root.dir, "rtl", "chrome stays RTL");
  api.dispose();
  api.render([{ surface: "chat", logical: "שלום" }]);
  assert.equal(copiedText(root, range => range.selectNodeContents(root)), "", "dispose removes the copy handler");
  return snapshots;
}

function exerciseAcademy(fixture, { mountApi, root, mountLessonFn, explainThisFn, sent }) {
  const quote = fixture.logical.split(/\s+/u).filter(Boolean).join(" ");
  const lesson = {
    event_id: "evt-bundle-1",
    event_text: fixture.logical,
    surface: fixture.surface,
    isolates: fixture.isolates,
    concepts: ["git"],
    beginner: `הסבר למתחילים על פקודה (\u2068evt-bundle-1\u2069): ״\u2068${quote}\u2069״`,
    practical: `הסבר מעשי על פקודה (\u2068evt-bundle-1\u2069): ״\u2068${quote}\u2069״`,
    advanced: `הסבר מתקדם על פקודה (\u2068evt-bundle-1\u2069): ״\u2068${quote}\u2069״`,
  };
  const view = mountApi.academy({ lesson });
  const snapshots = {};
  const depthLabels = { beginner: "למתחילים", practical: "מעשי", advanced: "מתקדם" };
  const bytes = Buffer.from(fixture.logical, "utf8");

  for (const depth of ["beginner", "practical", "advanced"]) {
    if (depth === "advanced") {
      const tab = [...view.element.querySelectorAll("button")].find(node => node.dataset.depth === "advanced");
      assert.ok(tab, "advanced tab exists");
      tab.dispatchEvent({ type: "click" });
    } else {
      view.show(depth);
    }
    const where = `academy-bundle/${depth}`;
    assert.equal(view.element.dataset.depth, depth, where + ": depth");
    assert.equal(view.element.dataset.eventId, lesson.event_id, where + ": event id");
    assert.equal(controls.test(view.element.textContent), false, where + ": no bidi controls");
    assert.equal(view.element.querySelectorAll("a, img, iframe, script, link").length, 0, where + ": no remote nodes");

    const sections = [...view.element.querySelectorAll("section")];
    const cited = sections.find(node => node.className.split(" ").includes("surface-academy-event"));
    const body = sections.find(node => node.className.split(" ").includes("surface-academy-body"));
    assert.ok(cited, where + ": cited event section");
    assert.ok(body, where + ": body section");
    for (const span of fixture.isolates) {
      const text = bytes.subarray(span.start_utf8, span.end_utf8).toString("utf8");
      assert.equal([...cited.querySelectorAll("bdi")].some(node => node.textContent === text && node.dir === "ltr"),
        true, where + ": cited LTR isolate " + text);
    }
    const bodyBdis = [...body.querySelectorAll("bdi")];
    assert.equal(bodyBdis.some(node => node.textContent === lesson.event_id && node.dir === "auto"), true,
      where + ": body cites event_id with auto direction");
    assert.equal(bodyBdis.some(node => node.textContent === quote && node.dir === "auto"), true,
      where + ": body cites event text with auto direction");
    assert.equal(body.textContent.includes(depthLabels[depth]), true, where + ": depth Hebrew label");
    assert.equal(copiedText(root, range => range.selectNodeContents(cited)), fixture.logical,
      where + ": cited copy returns logical bytes");
    assert.equal(controls.test(copiedText(root, range => range.selectNodeContents(body))), false,
      where + ": body copy has no bidi controls");
    snapshots[depth] = serialize(view.element);
  }

  view.dispose();
  assert.equal(root.childNodes.length, 0, "academy dispose removes view");
  assert.equal(copiedText(root, range => range.selectNodeContents(root)), "", "academy dispose clears copy registry");

  const sentBefore = sent.length;
  const cmdDefault = mountApi.explain({ id: lesson.event_id }, { project_id: "demo", expected_rev: 3, opId: () => "op-academy" });
  assert.equal(sent.length, sentBefore + 1, "explain emits one command");
  assert.deepEqual(JSON.parse(JSON.stringify(cmdDefault)), {
    jsonrpc: "2.0",
    id: cmdDefault.id,
    method: "academy.explain",
    params: { op_id: "op-academy", project_id: "demo", expected_rev: 3, schema: "0.0", event_id: lesson.event_id, force: true },
  });
  assert.deepEqual(sent.at(-1), cmdDefault, "sent received explain command");

  const cmdNoForce = mountApi.explain({ id: lesson.event_id }, { project_id: "demo", expected_rev: 4, force: false, opId: () => "op-academy-2" });
  assert.equal(cmdNoForce.params.force, false, "explain respects force=false");

  if (mountLessonFn && explainThisFn) {
    const directHost = createHost();
    const directView = mountLessonFn(directHost.main, { lesson });
    assert.equal(directView.depth, "beginner");
    assert.equal(directView.show("practical"), "practical");
    directView.dispose();
    const directSent = [];
    const directCmd = explainThisFn(
      { send: message => directSent.push(message), project_id: "demo", expected_rev: 5, opId: () => "op-direct" },
      { id: "evt-direct" },
      { force: false },
    );
    assert.equal(directSent.length, 1);
    assert.equal(directCmd.method, "academy.explain");
    assert.equal(directCmd.params.event_id, "evt-direct");
    assert.equal(directCmd.params.force, false);
  }

  mountApi.dispose();
  return snapshots;
}

const [{ fixtures }, parts] = await Promise.all([
  read("../../../fixtures/hebrew/corpus.json").then(JSON.parse),
  loadParts(),
]);
const applicable = fixtures.filter(fixture => fixture.surface !== "terminal");
assert.equal(fixtures.length - applicable.length, 1, "terminal fixture is owned by the terminal surface");
for (const fixture of applicable) {
  assert.deepEqual(corpusDirections(fixture), [fixture.direction].flat(2), fixture.id + ": first-strong oracle");
}

assert.doesNotMatch(parts.css, /\b(?:left|right)\b/u, "CSS uses logical directions");
assert.doesNotMatch(parts.indexSource + parts.rendererSource, /\b(?:left|right)\b/u, "renderer has no physical left/right");
assert.match(parts.css, /text-align:\s*start/u, "alignment follows the block direction");
assert.doesNotMatch(parts.css, /animation/u, "the surface does not animate");
for (const selector of [
  ".surface-academy",
  ".surface-academy-event",
  ".surface-academy-tabs",
  ".surface-academy-body",
  ".surface-academy-concepts",
]) {
  assert.equal(parts.css.includes(selector), true, `CSS includes ${selector}`);
}

const built = createBundle(parts);
const digest = value => createHash("sha256").update(value).digest("base64");
assert.match(built.html, /<html lang="he" dir="rtl">/u);
assert.match(built.html, /<title>ערכת תצוגה<\/title>/u);
assert.equal(built.html.includes(`script-src 'sha256-${digest(built.embedded)}'`), true, "script hash");
assert.equal(built.html.includes(`style-src 'sha256-${digest(built.css)}'`), true, "style hash");
assert.match(built.html, /default-src 'none'/u);
// The inlined editor contains one SVG-namespace string inside a cursor data
// URL. Nothing fetches it: the page CSP is default-src 'none'. Matching the
// scheme alone also mistook the engine's "windows:" platform table for a URL.
const remote = [...new Set(built.html.match(/\b(?:https?|wss?):\/\/[^"'\\\s<>]+/gu) ?? [])];
assert.deepEqual(remote, ["http://www.w3.org/2000/svg"], "offline bundle has no remote URL");
assert.equal(built.css, parts.css);

const moduleFile = join(tmpdir(), `knobler-surface-module-${process.pid}.mjs`);
await writeFile(moduleFile, built.moduleSource);
const webModule = await import(pathToFileURL(moduleFile).href);
assert.equal(typeof webModule.mount, "function");
assert.equal(typeof webModule.renderBlock, "function");
assert.equal(typeof webModule.mountLesson, "function");
assert.equal(typeof webModule.explainThis, "function");
assert.deepEqual(webModule.depths, ["beginner", "practical", "advanced"]);
assert.deepEqual(depthsSource, webModule.depths);

let sent = null;
let seen = null;
const sourceHost = createHost();
const sourceApi = mountSource(sourceHost.main, {
  catalog: parts.catalog,
  onEvent: message => { seen = message; },
  send: command => { sent = command; },
});
sourceApi.receive({ event: "ready" });
sourceApi.send({ method: "host.ping" });
assert.deepEqual(seen, { event: "ready" });
assert.deepEqual(sent, { method: "host.ping" });
const fromSource = exercise(sourceHost.main, sourceApi, applicable, parts.catalog.errors);

const moduleHost = createHost();
const moduleApi = webModule.mount(moduleHost.main, {
  send: command => { sent = command; },
});
moduleApi.send({ method: "host.ping" });
assert.deepEqual(sent, { method: "host.ping" });
const fromModule = exercise(moduleHost.main, moduleApi, applicable, parts.catalog.errors);
assert.deepEqual(fromModule, fromSource, "baked catalog bundle matches the source renderer");

const page = bootPage(built.embedded);
page.api.send({ method: "host.ping" });
const fromPage = exercise(page.main, page.api, applicable, parts.catalog.errors);
assert.deepEqual(fromPage, fromModule, "WKWebView page matches the web module");

const academyFixture = applicable.find(fixture => fixture.id === "path");
const academySourceHost = createHost();
const academySourceSent = [];
const academySourceApi = mountSource(academySourceHost.main, {
  catalog: parts.catalog,
  send: message => academySourceSent.push(message),
});
const academyFromSource = exerciseAcademy(academyFixture, {
  mountApi: academySourceApi,
  root: academySourceHost.main,
  mountLessonFn: mountLessonSource,
  explainThisFn: explainThisSource,
  sent: academySourceSent,
});

const academyModuleHost = createHost();
const academyModuleSent = [];
const academyModuleApi = webModule.mount(academyModuleHost.main, {
  send: message => academyModuleSent.push(message),
});
const academyFromModule = exerciseAcademy(academyFixture, {
  mountApi: academyModuleApi,
  root: academyModuleHost.main,
  mountLessonFn: webModule.mountLesson,
  explainThisFn: webModule.explainThis,
  sent: academyModuleSent,
});
assert.deepEqual(academyFromModule, academyFromSource, "Academy bundle matches source");

const academyPage = bootPage(built.embedded);
const academyPageSent = [];
academyPage.window.webkit = {
  messageHandlers: {
    surface: { postMessage: message => academyPageSent.push(message) },
  },
};
const academyFromPage = exerciseAcademy(academyFixture, {
  mountApi: academyPage.api,
  root: academyPage.main,
  sent: academyPageSent,
});
assert.deepEqual(academyFromPage, academyFromModule, "WKWebView Academy matches the web module");

if (process.env.UPDATE_SNAP === "1") {
  await writeFile(snapUrl, JSON.stringify(fromModule, null, 2) + "\n");
  console.log(`updated ${snapUrl.pathname}`);
} else {
  const expected = JSON.parse(await readFile(snapUrl, "utf8"));
  assert.deepEqual(Object.keys(fromModule), Object.keys(expected), "snapshot keys");
  for (const key of Object.keys(expected)) assert.equal(fromModule[key], expected[key], key + ": snapshot");
}

await rm(moduleFile, { force: true });
const dir = await writeBundle({
  "index.html": built.html,
  "surface.js": built.moduleSource,
  "surface.css": built.css,
});
assert.equal(await readFile(join(dir, "index.html"), "utf8"), built.html, "written bundle matches");
assert.equal(await readFile(join(dir, "surface.js"), "utf8"), built.moduleSource, "written module matches");
const where = basename(dir) === "dist" ? "dist" : dir;
console.log(`headless snapshots: ${applicable.length} corpus fixtures, markdown CRLF, partial copy, ${Object.keys(parts.catalog.errors).length} Hebrew errors; Academy 3-depth bundle ok; copy bytes match; bundle ${where}`);
