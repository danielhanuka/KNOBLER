// T84: headless snapshot tests for the Academy lesson view at three depths on
// the Hebrew corpus. Lessons are built the way crates/knobler-learn
// (Lesson::generate) builds them: a cited event wrapped in U+2068/U+2069.
// The cited event keeps the fixture surface and UTF-8 isolates.
// Run: node web/surface/academy/test/academy.mjs  (UPDATE=1 rewrites the snapshot)

import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { createHost, serialize } from "../../test/dom.mjs";
import { depths, explainThis, mountLesson } from "../academy.js";

const corpus = JSON.parse(await readFile(new URL("../../../../fixtures/hebrew/corpus.json", import.meta.url), "utf8"));
const snapUrl = new URL("./academy.snap.json", import.meta.url);
const controls = /[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u;
const kinds = { chat: ["decision", "החלטה"], code: ["command", "פקודה"], diff: ["diff", "שינוי"], terminal: ["error", "שגיאה"] };

function lessonFor(fixture, index) {
  const [, kindHe] = kinds[fixture.surface] ?? ["command", "פקודה"];
  const id = `evt-${index + 1}`;
  const quote = fixture.logical.split(/\s+/u).filter(Boolean).join(" ");
  const cite = `${kindHe} (\u2068${id}\u2069): ״\u2068${quote}\u2069״`;
  return {
    event_id: id,
    event_text: fixture.logical,
    surface: fixture.surface,
    isolates: fixture.isolates,
    concepts: ["git"],
    beginner: `הסבר למתחילים על ${cite}\nגיט: שומר היסטוריה של שינויים.`,
    practical: `הסבר מעשי על ${cite}\nגיט: בדקו את התוצאה לפני המשך.`,
    advanced: `הסבר מתקדם על ${cite}\nגיט: עקבו אחר שרשרת האירועים.`,
  };
}

const all = root => { const out = []; const walk = n => { for (const c of n.childNodes) if (c.nodeType === 1) { out.push(c); walk(c); } }; walk(root); return out; };
const byClass = (root, name) => all(root).find(n => n.className.split(" ").includes(name));
const byRole = (root, role) => all(root).filter(n => n.getAttribute("role") === role);
const quoteOf = fixture => fixture.logical.split(/\s+/u).filter(Boolean).join(" ");
const snapshots = {};
const fixtures = corpus.fixtures;
assert.ok(fixtures.length > 0, "corpus is empty");

for (const [index, fixture] of fixtures.entries()) {
  const lesson = lessonFor(fixture, index);
  const host = createHost();
  const registry = [];
  const view = mountLesson(host.main, {
    lesson,
    registerCopy: block => { registry.push(block); return () => registry.splice(registry.indexOf(block), 1); },
  });
  const root = view.element;
  snapshots[fixture.id] = {};
  const bytes = Buffer.from(fixture.logical, "utf8");
  for (const depth of depths) {
    view.show(depth);
    const where = `${fixture.id}/${depth}`;
    assert.equal(root.dataset.depth, depth, where + ": depth");
    assert.equal(controls.test(root.textContent), false, where + ": no bidi controls in the DOM");
    assert.equal(root.querySelectorAll("a, img, iframe, script, link").length, 0, where + ": no remote nodes");
    const cited = byClass(root, "surface-academy-event");
    assert.equal(cited.dataset.surface, fixture.surface, where + ": cited surface");
    // Tabs are cell breaks, so the visible text has the cell values without the separator.
    const firstLine = fixture.logical.split(/\r\n|\r|\n/u)[0].replaceAll("\t", "");
    assert.equal(cited.textContent.includes(firstLine), true, where + ": event text shown");
    for (const span of fixture.isolates) {
      const text = bytes.subarray(span.start_utf8, span.end_utf8).toString("utf8");
      assert.equal([...cited.querySelectorAll("bdi")].some(node => node.textContent === text), true,
        where + ": isolate " + text);
    }
    if (fixture.surface === "code" || fixture.surface === "diff" || fixture.surface === "terminal") {
      const pres = cited.querySelectorAll("pre");
      assert.equal(pres.length, 1, where + ": one LTR block");
      assert.equal(pres[0].dir, "ltr", where + ": ltr block");
      assert.equal(cited.querySelector("p"), null, where + ": not paragraphs");
    } else if (fixture.surface === "list") {
      assert.equal(cited.querySelector("p"), null, where + ": list is not paragraphs");
      assert.ok(cited.querySelector("li"), where + ": list item");
    } else if (fixture.surface === "table") {
      assert.ok(cited.querySelector("table"), where + ": table");
      assert.equal(cited.querySelector("td").textContent, fixture.logical.split("\t")[0], where + ": first cell");
      for (const cell of cited.querySelectorAll("td")) {
        assert.equal(cell.textContent.includes("\t"), false, where + ": tab is a cell break");
        assert.equal(cell.dir, "auto", where + ": cell direction");
      }
    } else {
      assert.equal(cited.querySelector("pre"), null, where + ": chat is not a code block");
      assert.equal(cited.querySelector("p").dir, "auto", where + ": paragraph direction");
    }
    const body = byClass(root, "surface-academy-body");
    const bodyBdiNodes = [...body.querySelectorAll("bdi")];
    const bodyBdi = bodyBdiNodes.map(node => node.textContent);
    assert.equal(bodyBdi.includes(lesson.event_id), true, where + ": event id is an isolate");
    assert.equal(bodyBdi.includes(quoteOf(fixture)), true, where + ": quoted event is an isolate");
    assert.equal(body.textContent.includes({ beginner: "למתחילים", practical: "מעשי", advanced: "מתקדם" }[depth]), true, where + ": depth wording");
    for (const node of bodyBdiNodes) assert.equal(node.dir, "auto", where + ": FSI uses first-strong direction");
    for (const node of cited.querySelectorAll("bdi, code")) assert.equal(node.dir, "ltr", where + ": cited technical isolate direction");
    for (const node of byClass(root, "surface-academy-concepts").querySelectorAll("bdi")) {
      assert.equal(node.dir, "ltr", where + ": concept id direction");
    }
    assert.equal(registry.length, 2, where + ": copy registry holds event and body only");
    assert.equal(registry[0].logical, fixture.logical, where + ": copy source is the logical event");
    assert.equal(controls.test(registry[1].logical), false, where + ": depth copy has no bidi controls");
    snapshots[fixture.id][depth] = serialize(root);
  }
  const selected = byRole(root, "tab").filter(tab => tab.getAttribute("aria-selected") === "true");
  assert.equal(selected.length, 1, fixture.id + ": one selected tab");
  view.dispose();
  assert.equal(registry.length, 0, fixture.id + ": dispose releases copy registry");
  assert.equal(host.main.childNodes.length, 0, fixture.id + ": dispose removes view");
}

// Tabs switch depth by click; unknown depth is rejected.
{
  const host = createHost();
  const view = mountLesson(host.main, { lesson: lessonFor(fixtures[0], 0) });
  const tab = byRole(view.element, "tab").find(node => node.dataset.depth === "advanced");
  tab.dispatchEvent({ type: "click" });
  assert.equal(view.depth, "advanced");
  assert.throws(() => view.show("expert"), RangeError);
}

// Learning off or nothing to teach: a Hebrew note, no teaching.
{
  const host = createHost();
  const view = mountLesson(host.main, { lesson: null });
  assert.equal(byRole(view.element, "tab").length, 0);
  assert.match(view.element.textContent, /לימוד כבוי/u);
}

// A missing depth string does not throw; the other depths still render.
{
  const host = createHost();
  const lesson = lessonFor(fixtures[0], 0);
  delete lesson.beginner;
  const view = mountLesson(host.main, { lesson });
  assert.equal(view.depth, "beginner");
  assert.equal(controls.test(view.element.textContent), false);
  assert.equal(view.show("practical"), "practical");
  assert.equal(byClass(view.element, "surface-academy-body").textContent.includes("מעשי"), true);
}

// Explicit LRI/RLI and first-strong FSI retain their distinct directions.
{
  const host = createHost();
  const lesson = {
    event_id: "evt-directions",
    event_text: "אירוע",
    beginner: "ערכים: \u2066Status 42\u2069, \u2067שלום עולם\u2069, \u206842 בדיקות הושלמו.\u2069",
    practical: "מעשי",
    advanced: "מתקדם",
  };
  const view = mountLesson(host.main, { lesson });
  const body = byClass(view.element, "surface-academy-body");
  const actual = [...body.querySelectorAll("bdi")].map(node => ({ text: node.textContent, dir: node.dir }));
  assert.deepEqual(actual, [
    { text: "Status 42", dir: "ltr" },
    { text: "שלום עולם", dir: "rtl" },
    { text: "42 בדיקות הושלמו.", dir: "auto" },
  ]);
  assert.equal(controls.test(view.element.textContent), false);
}

// An isolate cannot span paragraph or cell boundaries. Keep its logical text
// and drop only that rendering range instead of throwing from renderBlock.
{
  const host = createHost();
  const registry = [];
  const raw = {
    beginner: "הסבר: \u2068שורה 1\nשורה 2\u2069",
    practical: "הסבר: \u2067שם\tStatus\u2069",
    advanced: "הסבר: \u2066left\rright\u2069",
  };
  const expected = {
    beginner: "הסבר: שורה 1\nשורה 2",
    practical: "הסבר: שם\tStatus",
    advanced: "הסבר: left\rright",
  };
  const view = mountLesson(host.main, {
    lesson: { event_id: "evt-breaks", event_text: "אירוע", ...raw },
    registerCopy: block => { registry.push(block); return () => registry.splice(registry.indexOf(block), 1); },
  });
  for (const depth of depths) {
    view.show(depth);
    const body = byClass(view.element, "surface-academy-body");
    assert.equal(body.querySelectorAll("bdi").length, 0, depth + ": no cross-boundary isolate");
    assert.equal(registry[1].logical, expected[depth], depth + ": logical copy is preserved");
    assert.equal(controls.test(view.element.textContent), false, depth + ": controls stripped");
  }
  view.dispose();
}

// Bidi controls in the cited event and in concept ids never reach the DOM.
// An isolate that sat after a control still names the same characters.
{
  const host = createHost();
  const registry = [];
  const raw = "נפתח \u202e(src/a.ts).";
  const token = "src/a.ts";
  const at = raw.indexOf(token);
  const start = Buffer.from(raw.slice(0, at), "utf8").length;
  const lesson = {
    event_id: "\u202eevt-rlo",
    event_text: "שלום \u202e.txt/terces",
    surface: "chat",
    isolates: [],
    concepts: ["\u202egit", "\u202e"],
    beginner: "הסבר למתחילים על פקודה (\u2068evt-rlo\u2069): ״\u2068שלום \u202e.txt/terces\u2069״",
    practical: "הסבר מעשי",
    advanced: "הסבר מתקדם",
  };
  const view = mountLesson(host.main, {
    lesson,
    registerCopy: block => { registry.push(block); return () => {}; },
  });
  assert.equal(view.element.textContent.includes("\u202e"), false, "RLO stripped from event, body and concepts");
  assert.equal(view.element.dataset.eventId, "evt-rlo", "event id attribute drops bidi controls");
  assert.equal(registry[0].logical.includes("\u202e"), false, "event copy drops the control");
  const concepts = [...byClass(view.element, "surface-academy-concepts").querySelectorAll("bdi")].map(node => node.textContent);
  assert.deepEqual(concepts, ["git"]);
  const bodyBdi = [...byClass(view.element, "surface-academy-body").querySelectorAll("bdi")].map(node => node.textContent);
  assert.equal(bodyBdi.includes("evt-rlo"), true);
  assert.equal(bodyBdi.includes("שלום .txt/terces"), true);

  const shifted = {
    ...lesson,
    event_text: raw,
    isolates: [{ start_utf8: start, end_utf8: start + Buffer.from(token, "utf8").length }],
  };
  const again = mountLesson(host.main, { lesson: shifted });
  const cited = byClass(again.element, "surface-academy-event");
  assert.equal([...cited.querySelectorAll("bdi")].some(node => node.textContent === token), true, "isolate follows the stripped control");
  assert.equal(controls.test(again.element.textContent), false);
}

// Markup in the cited event stays text.
{
  const host = createHost();
  const lesson = lessonFor(fixtures[0], 0);
  lesson.event_text = "<script>alert(1)</script>";
  lesson.surface = "chat";
  lesson.isolates = [];
  const view = mountLesson(host.main, { lesson });
  assert.equal(view.element.querySelectorAll("script, iframe, img, a, link").length, 0);
  assert.equal(view.element.textContent.includes("<script>alert(1)</script>"), true);
}

// The daemon lesson has no surface or isolates. The host passes them beside it.
{
  const fixture = fixtures.find(item => item.id === "path");
  const lesson = lessonFor(fixture, fixtures.indexOf(fixture));
  const { surface, isolates } = lesson;
  delete lesson.surface;
  delete lesson.isolates;
  const host = createHost();
  const view = mountLesson(host.main, { lesson, surface, isolates });
  const cited = byClass(view.element, "surface-academy-event");
  const text = Buffer.from(fixture.logical, "utf8").subarray(isolates[0].start_utf8, isolates[0].end_utf8).toString("utf8");
  assert.equal(cited.dataset.surface, "chat");
  assert.equal([...cited.querySelectorAll("bdi")].some(node => node.textContent === text), true, "host-supplied isolate");
}

// Explain-this sends one KCP command citing the event id.
{
  const sent = [];
  const message = explainThis({ send: m => sent.push(m), project_id: "demo", expected_rev: 3, opId: () => "op-1" }, { id: "evt-9" });
  assert.equal(sent.length, 1);
  assert.deepEqual(message.params, { op_id: "op-1", project_id: "demo", expected_rev: 3, schema: "0.0", event_id: "evt-9", force: true });
  assert.equal(message.method, "academy.explain");
}

if (process.env.UPDATE === "1") {
  await writeFile(snapUrl, JSON.stringify(snapshots, null, 2) + "\n");
  console.log("snapshot written");
} else {
  const expected = JSON.parse(await readFile(snapUrl, "utf8"));
  assert.deepEqual(snapshots, expected, "snapshot drift (UPDATE=1 to accept)");
}
console.log(`academy: ${fixtures.length} fixtures x ${depths.length} depths ok`);
