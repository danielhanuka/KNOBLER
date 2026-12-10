import { renderBlock } from "../src/render.js";

// Academy lesson view and explain-this. A lesson is the daemon's
// `academy.*` payload: { event_id, event_text, concepts, beginner, practical,
// advanced }. The host also supplies the cited event's `surface` and UTF-8
// `isolates` (on the lesson or as mount options). The view shows that event,
// then one of three depths. It keeps no state beyond the chosen depth; the
// daemon owns mastery. Requests leave only as KCP commands through `send`.

export const depths = ["beginner", "practical", "advanced"];

const academyLabels = {
  title: "הסבר על האירוע",
  event: "האירוע שצוטט",
  concepts: "מושגים",
  beginner: "למתחילים",
  practical: "מעשי",
  advanced: "מתקדם",
  explain: "הסבר לי",
  empty: "לימוד כבוי או שהמושגים באירוע כבר נשלטים",
};

const academyEncoder = new TextEncoder();

function isBidiControl(ch) {
  const code = ch.codePointAt(0);
  return code === 0x61c || code === 0x200e || code === 0x200f ||
    (code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069);
}

function strip(value) {
  let out = "";
  for (const ch of String(value ?? "")) if (!isBidiControl(ch)) out += ch;
  return out;
}

function disjoint(ranges) {
  const sorted = [...ranges].sort((a, b) => a.start_utf8 - b.start_utf8 || a.end_utf8 - b.end_utf8);
  const out = [];
  let end = 0;
  for (const range of sorted) {
    if (range.end_utf8 <= range.start_utf8 || range.start_utf8 < end) continue;
    out.push(range);
    end = range.end_utf8;
  }
  return out;
}

// Lesson::generate wraps each inserted value in FSI/PDI (U+2068/U+2069).
// The controls never reach the DOM. Innermost pairs become isolate ranges in
// the stripped string and retain their direction: LRI=LTR, RLI=RTL, FSI=auto.
// A range containing a block/cell break is left as plain text because the
// shared renderer cannot represent one isolate across those boundaries.
function presentDepth(raw) {
  const text = typeof raw === "string" ? raw : "";
  const opens = [];
  const ranges = [];
  const directions = { "\u2066": "ltr", "\u2067": "rtl", "\u2068": "auto" };
  let byte = 0;
  let logical = "";
  for (const ch of text) {
    const direction = directions[ch];
    if (direction) {
      if (opens.length) opens[opens.length - 1].hasChild = true;
      opens.push({ byte, hasChild: false, hasBreak: false, dir: direction });
      continue;
    }
    if (ch === "\u2069") {
      const open = opens.pop();
      if (open && byte > open.byte && !open.hasChild && !open.hasBreak) {
        ranges.push({ start_utf8: open.byte, end_utf8: byte, dir: open.dir });
      }
      continue;
    }
    if (isBidiControl(ch)) continue;
    if (ch === "\r" || ch === "\n" || ch === "\t") {
      if (opens.length) opens[opens.length - 1].hasBreak = true;
    }
    logical += ch;
    byte += academyEncoder.encode(ch).length;
  }
  return { logical, isolates: disjoint(ranges) };
}

// Drop bidi controls from the cited event and shift isolate offsets onto the
// cleaned UTF-8 so a path or command still names the same characters.
function presentEvent(logical, isolates = []) {
  const source = String(logical ?? "");
  let cleaned = "";
  let byte = 0;
  let removed = 0;
  const removedAt = new Map([[0, 0]]);
  for (const ch of source) {
    const size = academyEncoder.encode(ch).length;
    if (isBidiControl(ch)) removed += size;
    else cleaned += ch;
    byte += size;
    removedAt.set(byte, removed);
  }
  const ranges = [];
  for (const span of isolates) {
    const startRemoved = removedAt.get(span.start_utf8);
    const endRemoved = removedAt.get(span.end_utf8);
    if (startRemoved === undefined || endRemoved === undefined) {
      ranges.push({ start_utf8: span.start_utf8, end_utf8: span.end_utf8 });
      continue;
    }
    ranges.push({
      start_utf8: span.start_utf8 - startRemoved,
      end_utf8: span.end_utf8 - endRemoved,
    });
  }
  return { logical: cleaned, isolates: disjoint(ranges) };
}

let academyCounter = 0;

function academyCommand(send, method, params, { project_id, expected_rev = 0, schema = "0.0", opId }) {
  const message = {
    jsonrpc: "2.0",
    id: `academy-${++academyCounter}`,
    method,
    params: { op_id: opId?.() ?? `academy-${Date.now()}-${academyCounter}`, project_id, expected_rev, schema, ...params },
  };
  send?.(message);
  return message;
}

// Explain-this: attach to any command, error or decision. Returns the KCP
// command that asks the daemon for a lesson citing that event.
export function explainThis(options, event, { force = true } = {}) {
  return academyCommand(options.send, "academy.explain", { event_id: event.id, force }, options);
}

export function mountLesson(root, { lesson, depth = "beginner", labels = {}, registerCopy = () => () => {}, ...options } = {}) {
  const document = root.ownerDocument;
  const text = { ...academyLabels, ...labels };
  const container = document.createElement("section");
  container.className = "surface-academy";
  container.setAttribute("role", "region");
  container.setAttribute("aria-label", text.title);
  root.append(container);
  const disposers = new Set();
  let current = depths.includes(depth) ? depth : "beginner";

  function block(parent, logical, surface, isolates) {
    // renderBlock has no terminal branch. A cited terminal event is the
    // logical text, shown as one LTR block the same way code is.
    const rendered = renderBlock(document, {
      surface: surface === "terminal" ? "code" : surface,
      logical,
      isolates,
    });
    // The shared renderer defaults technical isolates to LTR. Lesson-depth
    // ranges also carry the source control's direction; restore it without
    // changing the logical copy source. Cited-event isolates stay LTR.
    const nodes = [...rendered.element.querySelectorAll("bdi")];
    nodes.forEach((node, index) => {
      if (isolates[index]?.dir) node.dir = isolates[index].dir;
    });
    parent.append(rendered.element);
    disposers.add(registerCopy(rendered));
    return rendered;
  }

  function draw() {
    for (const dispose of disposers) dispose();
    disposers.clear();
    container.replaceChildren();
    if (!lesson) {
      const note = document.createElement("p");
      note.dir = "auto";
      note.append(document.createTextNode(text.empty));
      container.append(note);
      return;
    }
    container.dataset.depth = current;
    container.dataset.eventId = strip(lesson.event_id);

    const surface = lesson.surface || options.surface || "chat";
    const event = presentEvent(lesson.event_text, lesson.isolates ?? options.isolates ?? []);
    const cited = document.createElement("section");
    cited.className = "surface-academy-event";
    cited.dataset.surface = surface;
    const heading = document.createElement("h3");
    heading.dir = "auto";
    heading.append(document.createTextNode(text.event));
    cited.append(heading);
    block(cited, event.logical, surface, event.isolates);
    container.append(cited);

    const tabs = document.createElement("div");
    tabs.setAttribute("role", "tablist");
    tabs.className = "surface-academy-tabs";
    for (const name of depths) {
      const tab = document.createElement("button");
      tab.setAttribute("type", "button");
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-selected", String(name === current));
      tab.dataset.depth = name;
      tab.append(document.createTextNode(text[name]));
      tab.addEventListener("click", () => show(name));
      tabs.append(tab);
    }
    container.append(tabs);

    const depthText = presentDepth(lesson[current]);
    const panel = document.createElement("section");
    panel.setAttribute("role", "tabpanel");
    panel.className = "surface-academy-body";
    block(panel, depthText.logical, "chat", depthText.isolates);
    container.append(panel);

    const conceptIds = (lesson.concepts ?? []).map(id => strip(id)).filter(id => id.length > 0);
    if (conceptIds.length) {
      const list = document.createElement("p");
      list.dir = "auto";
      list.className = "surface-academy-concepts";
      list.append(document.createTextNode(text.concepts + ": "));
      conceptIds.forEach((id, index) => {
        if (index) list.append(document.createTextNode(", "));
        const code = document.createElement("bdi");
        code.dir = "ltr";
        code.className = "surface-isolate";
        code.append(document.createTextNode(id));
        list.append(code);
      });
      container.append(list);
    }
  }

  function show(name) {
    if (!depths.includes(name)) throw new RangeError(`Unknown depth ${name}`);
    current = name;
    draw();
    return current;
  }

  draw();
  return {
    element: container,
    show,
    get depth() { return current; },
    dispose() {
      for (const dispose of disposers) dispose();
      disposers.clear();
      container.parentNode?.removeChild(container);
    },
  };
}
