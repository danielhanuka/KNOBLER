import { renderMermaid } from "./mermaid.js";

const encoder = new TextEncoder();

function isolationRanges(logical, isolates) {
  if (!isolates.length) return [];
  const indices = new Map([[0, 0]]);
  let byte = 0;
  let index = 0;
  for (const character of logical) {
    byte += encoder.encode(character).length;
    index += character.length;
    indices.set(byte, index);
  }

  let previousEnd = 0;
  return isolates.map(({ start_utf8, end_utf8 }) => {
    const start = indices.get(start_utf8);
    const end = indices.get(end_utf8);
    if (start === undefined || end === undefined || start < previousEnd || end <= start ||
        /[\r\n\t]/u.test(logical.slice(start, end))) {
      throw new RangeError("Invalid UTF-8 isolation range");
    }
    previousEnd = end;
    return { start, end };
  });
}

export function renderBlock(document, { surface = "chat", logical, isolates = [] }) {
  const element = document.createElement("section");
  const ranges = isolationRanges(logical, isolates);
  const fragments = [];

  function appendText(parent, start, end) {
    if (start === end) return;
    const node = document.createTextNode(logical.slice(start, end));
    fragments.push({ node, offset: start });
    parent.append(node);
  }

  function appendIsolated(parent, tag, start, end) {
    const isolate = document.createElement(tag);
    isolate.dir = "ltr";
    isolate.className = "surface-isolate";
    appendText(isolate, start, end);
    parent.append(isolate);
  }

  function inline(parent, start, end, markdown = false) {
    const tokens = markdown
      ? logical.slice(start, end).matchAll(/`([^`]+)`|\*\*([^*]+)\*\*|\*([^*]+)\*/gu)
      : [];
    let cursor = start;
    for (const token of tokens) {
      const open = start + token.index;
      const close = open + token[0].length;
      if (ranges.some(range => range.start < close && range.end > open)) continue;
      plain(parent, cursor, open);
      const content = token[1] ?? token[2] ?? token[3];
      const contentStart = open + (token[2] ? 2 : 1);
      if (token[1]) {
        appendIsolated(parent, "code", contentStart, contentStart + content.length);
      } else {
        const emphasis = document.createElement(token[2] ? "strong" : "em");
        appendText(emphasis, contentStart, contentStart + content.length);
        parent.append(emphasis);
      }
      cursor = close;
    }
    plain(parent, cursor, end);
  }

  function plain(parent, start, end) {
    let cursor = start;
    for (const range of ranges) {
      if (range.end <= start) continue;
      if (range.start >= end) break;
      const from = Math.max(start, range.start);
      const to = Math.min(end, range.end);
      appendText(parent, cursor, from);
      appendIsolated(parent, "bdi", from, to);
      cursor = to;
    }
    appendText(parent, cursor, end);
  }

  const lines = Array.from(logical.matchAll(/[^\r\n]*(?:\r\n|\r|\n|$)/gu), match => ({
    start: match.index,
    end: match.index + match[0].replace(/[\r\n]+$/u, "").length,
    next: match.index + match[0].length,
  }));
  if (lines.at(-1).start === logical.length) lines.pop();

  function pre() {
    const block = document.createElement("pre");
    block.dir = "ltr";
    element.append(block);
    return block;
  }

  if (surface === "diff") {
    const block = pre();
    for (const { start, end, next } of lines) {
      const row = document.createElement("span");
      row.className = "surface-diff-line";
      const line = logical.slice(start, end);
      const header = /^(?:---|\+\+\+) /u.test(line);
      row.dataset.kind = header || line.startsWith("@@") ? "header"
        : line.startsWith("+") ? "added" : line.startsWith("-") ? "removed" : "context";
      if (header && !ranges.some(range => range.start < end && range.end > start)) {
        appendText(row, start, start + 4);
        appendIsolated(row, "bdi", start + 4, end);
      } else {
        plain(row, start, end);
      }
      appendText(row, end, next);
      block.append(row);
    }
  } else if (surface === "code") {
    plain(pre(), 0, logical.length);
  } else if (surface === "table") {
    const table = document.createElement("table");
    for (const { start, end } of lines) {
      const row = table.insertRow();
      let offset = start;
      for (const value of logical.slice(start, end).split("\t")) {
        const cell = row.insertCell();
        cell.dir = "auto";
        plain(cell, offset, offset + value.length);
        offset += value.length + 1;
      }
    }
    element.append(table);
  } else {
    let list;
    for (let index = 0; index < lines.length; index++) {
      const { start, end } = lines[index];
      const line = logical.slice(start, end);
      const markdown = surface === "markdown";
      const fence = markdown && /^`{3}([\w-]*)\s*$/u.exec(line);
      if (fence) {
        const closing = lines.findIndex((candidate, position) =>
          position > index && /^`{3}\s*$/u.test(logical.slice(candidate.start, candidate.end)));
        if (closing !== -1) {
          list = undefined;
          const diagram = fence[1] === "mermaid" &&
            renderMermaid(document, logical.slice(lines[index].next, lines[closing].start));
          if (diagram) element.append(diagram);
          // The source text node stays in the DOM so copy returns the Markdown bytes.
          plain(pre(), lines[index].next, lines[closing].start);
          index = closing;
          continue;
        }
      }
      const marker = (markdown || surface === "list") && /^(?:[•*+-]|\d+[.)]) +/u.exec(line);
      if (marker) {
        if (!list) {
          list = document.createElement("ul");
          list.className = "surface-list";
          list.setAttribute("role", "list");
          element.append(list);
        }
        const item = document.createElement("li");
        item.dir = "auto";
        appendIsolated(item, "bdi", start, start + marker[0].trimEnd().length);
        inline(item, start + marker[0].trimEnd().length, end, markdown);
        list.append(item);
        continue;
      }

      list = undefined;
      if (!line) continue;
      const heading = markdown && /^(#{1,6}) +/u.exec(line);
      const paragraph = document.createElement(heading ? `h${heading[1].length}` : "p");
      paragraph.dir = "auto";
      inline(paragraph, start + (heading ? heading[0].length : 0), end, markdown);
      element.append(paragraph);
    }
  }

  return { element, logical, fragments };
}
