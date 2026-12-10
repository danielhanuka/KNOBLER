const editorType = new URL(location.href).searchParams.get("editor") === "monaco" ? "monaco" : "cm";
const results = document.querySelector("#results");
const host = document.querySelector("#editor");
const picker = document.querySelector("#fixture");
const sample = document.querySelector("#sample");
const log = [];
let editor;
let expectedBytes;
let expectedText;
let fixtureID;
let pending;
let revision = 0;

function record(kind, fields) {
  log.push({ kind, fixture: fixtureID, ...fields });
  results.textContent = JSON.stringify(log.slice(-12), null, 2);
}

function renderSample(id, value) {
  if (id === "bullets" || id === "numbered") {
    const list = document.createElement(id === "bullets" ? "ul" : "ol");
    for (const line of value.split("\n")) {
      const item = document.createElement("li");
      item.dir = "auto";
      item.textContent = line.replace(/^(?:•|\d+\.) /u, "");
      list.append(item);
    }
    sample.replaceChildren(list);
    return;
  }
  if (id === "table") {
    const table = document.createElement("table");
    const rows = value.split("\n").filter((_, index) => index !== 1);
    for (const [index, row] of rows.entries()) {
      const tr = table.insertRow();
      for (const content of row.split("|").slice(1, -1)) {
        const cell = document.createElement(index === 0 ? "th" : "td");
        cell.dir = "auto";
        cell.textContent = content.trim();
        tr.append(cell);
      }
    }
    sample.replaceChildren(table);
    return;
  }
  const block = document.createElement(["code", "diff", "terminal"].includes(id) ? "pre" : "p");
  block.dir = block.tagName === "PRE" ? "ltr" : "auto";
  block.style.whiteSpace = "pre-wrap";
  if (id === "terminal") {
    const status = document.createElement("span");
    status.style.color = "green";
    status.textContent = "OK";
    block.append(status, value.slice(value.indexOf("\x1b[0m") + 4));
  } else {
    const runs = /(?:https:\/\/example\.org\/v2|src\/שלום\.swift|src\/main\.rs|git status|GPT-5|2\.1\.0|2026-12-06|₪42\.50)/gu;
    let cursor = 0;
    for (const match of value.matchAll(runs)) {
      block.append(value.slice(cursor, match.index));
      const isolate = document.createElement("bdi");
      isolate.dir = "ltr";
      isolate.textContent = match[0];
      block.append(isolate);
      cursor = match.index + match[0].length;
    }
    block.append(value.slice(cursor));
  }
  sample.replaceChildren(block);
}

function observeEdit(kind) {
  const event = pending;
  if (!event || event.kind !== kind) return;
  pending = undefined;
  const updateMs = performance.now() - event.start;
  const currentRevision = revision;
  requestAnimationFrame(() => requestAnimationFrame(() => {
    if (revision !== currentRevision) return;
    record(kind, { key: event.key, updateMs, frameProxyMs: performance.now() - event.start,
      before: event.before, after: editor.selection() });
  }));
}

function load(id, value, bytes = new TextEncoder().encode(value)) {
  revision++;
  pending = undefined;
  fixtureID = id;
  expectedBytes = bytes;
  expectedText = value;
  editor?.dispose();
  renderSample(id, value);
  editor = mount(host, value, () => observeEdit("edit"), () => observeEdit("caret"));
}

host.addEventListener("keydown", event => {
  if (!event.isTrusted || event.isComposing || event.metaKey || event.ctrlKey || event.altKey) return;
  revision++;
  const kind = ["ArrowLeft", "ArrowRight"].includes(event.key) ? "caret" : "edit";
  pending = { kind, key: event.key, start: event.timeStamp,
    before: kind === "caret" ? editor.selection() : undefined };
}, true);

for (const type of ["compositionstart", "compositionupdate", "compositionend"]) {
  host.addEventListener(type, event => {
    record(type, { trusted: event.isTrusted, data: event.data, selection: editor.selection() });
  }, true);
}

document.querySelector("#paste").addEventListener("paste", event => {
  const value = event.clipboardData.getData("text/plain");
  const actual = new TextEncoder().encode(value);
  record("clipboard", {
    pastedBytes: actual.length,
    expectedBytes: expectedBytes.length,
    exactOriginal: actual.length === expectedBytes.length &&
      actual.every((byte, index) => byte === expectedBytes[index]),
    exactEditor: value === editor.text()
  });
});

document.querySelector("#reset").addEventListener("click", () => {
  revision++;
  pending = undefined;
  log.length = 0;
  results.textContent = "";
});

const [{ mount }, fixtures] = await Promise.all([
  import(editorType === "cm" ? "./cm.js" : "./monaco.js"),
  fetch("./fixtures.json").then(response => response.json())
]);
if (editorType === "monaco") {
  await new Promise((resolve, reject) => {
    const style = document.createElement("link");
    style.rel = "stylesheet";
    style.href = "./monaco.css";
    style.onload = resolve;
    style.onerror = reject;
    document.head.append(style);
  });
}

for (const [id] of fixtures) picker.add(new Option(id, id));
picker.onchange = () => {
  const [id, value] = fixtures[picker.selectedIndex];
  load(id, value);
};
document.querySelector("#file").onchange = async event => {
  const file = event.target.files[0];
  if (!file) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  try {
    load("local-file", new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes), bytes);
  } catch (error) {
    results.textContent = "יש לבחור קובץ טקסט בקידוד UTF-8.";
    console.error(error);
  }
};

picker.value = "code";
picker.onchange();
await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
record("mount", { navigationToFrameProxyMs: performance.now() });

function summarize(values) {
  const sorted = values.toSorted((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length ? {
    count: sorted.length,
    median: sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2,
    p95: sorted[Math.ceil(sorted.length * 0.95) - 1]
  } : { count: 0 };
}

window.spike = {
  log,
  state: () => ({ expectedText, actualText: editor.text(), selection: editor.selection() }),
  summary: () => Object.fromEntries(["edit", "caret"].map(kind => {
    const samples = log.filter(entry => entry.kind === kind);
    return [kind, {
      updateMs: summarize(samples.map(entry => entry.updateMs)),
      frameProxyMs: summarize(samples.map(entry => entry.frameProxyMs))
    }];
  }))
};
