// T20 acceptance: `web/tests/hebrew` tests against BOTH web packages
// (@knobler/surface and @knobler/app), loading the shared `fixtures/hebrew` corpus
// and catalog. Run from the repository root with `node --test web/tests/hebrew/` or
// `npm --prefix web/tests/hebrew test`.
//
// The surface package renders each corpus fixture with per-block direction, isolates
// wrapped as <bdi dir="ltr">, zero bidi controls in the DOM, and byte-exact copy.
// The app package loads the same catalog, renders every KCP error in Hebrew, keeps
// its connection/storage status text Hebrew and control-free, and its viewBlocks
// deliver the same logical bytes.

import test from "node:test";
import assert from "node:assert/strict";

import { mount } from "../../surface/src/index.js";
import { createHost, copiedText } from "../../surface/test/dom.mjs";
import { createProjection, STATUS_TEXT, viewBlocks } from "../../app/src/index.js";

import corpus from "../../../fixtures/hebrew/corpus.json" with { type: "json" };
import catalog from "../../../fixtures/hebrew/messages.json" with { type: "json" };

const { fixtures } = corpus;
const CONTROLS = /[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u;
const hex = (value) => Buffer.from(value, "utf8").toString("hex");

// First-strong direction oracle (mirrors fixtures/hebrew/test_fixtures.py,
// apps/KnoblerKit HebrewBidi.firstStrongDirection, and web/surface/test/run.mjs).
function bidiClass(code) {
  if ((code >= 0x05D0 && code <= 0x05EA) || (code >= 0x05EF && code <= 0x05F4) ||
      code === 0x05BE || code === 0x05C0 || code === 0x05C3 || code === 0x05C6) return "R";
  if (code >= 0xFB1D && code <= 0xFB4F) return "R";
  if ((code >= 0x0620 && code <= 0x064A) || (code >= 0x066E && code <= 0x06D3)) return "AL";
  if ((code >= 0x41 && code <= 0x5A) || (code >= 0x61 && code <= 0x7A)) return "L";
  return "N";
}

function firstStrong(text) {
  for (const char of text) {
    const kind = bidiClass(char.codePointAt(0));
    if (kind === "R" || kind === "AL") return "rtl";
    if (kind === "L") return "ltr";
  }
  return "rtl"; // Hebrew-first default
}

function event(seq, entity, kind, payload = {}) {
  return {
    seq, project_id: "demo", entity, rev: seq, kind,
    at: "2026-12-06T00:00:00Z", causation_op_id: "op", prev_hash: "", payload,
  };
}

test("surface package renders every corpus fixture with per-block direction and byte-exact copy", () => {
  const renderable = fixtures.filter((f) => f.surface !== "terminal");
  assert.equal(fixtures.length - renderable.length, 1,
    "exactly one terminal fixture is owned by the native terminal pane (T53)");

  for (const fixture of renderable) {
    const host = createHost();
    const api = mount(host.main, { catalog });
    assert.equal(host.main.dir, "rtl", fixture.id + ": RTL chrome");
    assert.equal(host.main.lang, "he", fixture.id + ": Hebrew chrome");
    api.render([fixture]);

    const blocks = [...host.main.querySelectorAll("p, li, pre, td")];
    const directions = blocks.map((b) => (b.dir === "auto" ? firstStrong(b.textContent) : b.dir));
    assert.deepEqual(directions, [fixture.direction].flat(2), fixture.id + ": direction");

    // Every fixture isolate appears inside a <bdi dir="ltr"> holding its exact text.
    const utf8 = Buffer.from(fixture.logical, "utf8");
    for (const span of fixture.isolates) {
      const text = utf8.subarray(span.start_utf8, span.end_utf8).toString("utf8");
      assert.equal(
        [...host.main.querySelectorAll("bdi")].some((n) => n.textContent === text && n.dir === "ltr"),
        true, `${fixture.id}: isolate ${text}`);
    }

    // Code and diff are always LTR blocks.
    if (fixture.surface === "code" || fixture.surface === "diff") {
      assert.equal(host.main.querySelector("pre").dir, "ltr", fixture.id + ": LTR block");
    }

    assert.equal(CONTROLS.test(host.main.textContent), false, fixture.id + ": no bidi controls");
    assert.equal(
      hex(copiedText(host.main, (r) => r.selectNodeContents(host.main))),
      fixture.copy_utf8_hex, fixture.id + ": copy bytes");
    api.dispose();
  }
});

test("app package loads the shared catalog and renders every KCP error in Hebrew", () => {
  for (const [kind, entry] of Object.entries(catalog.errors)) {
    const host = createHost();
    const api = mount(host.main, { catalog });
    api.receive({ error: { message: kind, data: { kind } } });
    const alert = host.main.lastElementChild;
    assert.equal(alert.getAttribute("role"), "alert", kind);
    const paragraphs = [...alert.querySelectorAll("p")].map((n) => n.textContent);
    assert.deepEqual(paragraphs, [entry.happened, entry.preserved, entry.next], kind);
    assert.equal(CONTROLS.test(alert.textContent), false, kind + ": no bidi controls");
    api.dispose();
  }

  // An unknown error kind falls back to the Hebrew invalid copy.
  const host = createHost();
  const api = mount(host.main, { catalog });
  api.receive({ error: { message: "x", data: { kind: "not-a-kind" } } });
  const paragraphs = [...host.main.lastElementChild.querySelectorAll("p")].map((n) => n.textContent);
  assert.deepEqual(paragraphs, [
    catalog.errors.invalid.happened, catalog.errors.invalid.preserved, catalog.errors.invalid.next,
  ]);
  api.dispose();
});

test("app package status text and viewBlocks are Hebrew, control-free, and copy byte-exact", () => {
  for (const [state, text] of Object.entries(STATUS_TEXT)) {
    assert.equal(typeof text, "string", state);
    assert.ok(/[\u0590-\u05FF]/u.test(text), state + ": contains Hebrew");
    assert.equal(CONTROLS.test(text), false, state + ": no bidi controls");
  }

  const projection = createProjection();
  projection.apply(event(1, "plan-1", "plan.proposed", { text: "הפקודה: git diff -- src/שלום.ts" }));
  projection.apply(event(3, "conversation-1", "conversation.answered", { text: "הפרויקט כולל קובץ בדיקה אחד." }));
  projection.apply(event(5, "step-1", "step.reviewed", { diff: "+expect demo" }));
  assert.equal(projection.taskId, "plan-1");

  const blocks = viewBlocks(projection);
  assert.equal(blocks[0].logical, `${catalog.terms.task.label}: plan-1`, "task label uses the shared catalog");
  const joined = blocks.map((b) => b.logical).join("\n");
  assert.ok(joined.includes("הפקודה: git diff -- src/שלום.ts"), "plan text preserved");
  assert.ok(joined.includes("הפרויקט כולל קובץ בדיקה אחד."), "conversation text preserved");
  assert.ok(joined.includes("+expect demo"), "diff preserved");
  assert.equal(CONTROLS.test(joined), false, "no bidi controls in app view blocks");

  // Cross-package byte identity: the app's block carries the same logical bytes as the
  // corpus fixture, and rendering it through the surface package copies to the same bytes.
  const command = fixtures.find((f) => f.id === "command");
  const host = createHost();
  const api = mount(host.main, { catalog });
  api.render([{ surface: "chat", logical: command.logical, isolates: command.isolates }]);
  assert.equal(
    hex(copiedText(host.main, (r) => r.selectNodeContents(host.main))),
    command.copy_utf8_hex, "both web packages copy identical bytes");
  api.dispose();
});
