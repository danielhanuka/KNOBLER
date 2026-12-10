// Minimal DOM for the web-app headless IDE suite. Derived from
// web/surface/test/dom.mjs (which has no `textContent` setter) with that setter
// added, because mountIde writes `status.textContent = …`. No layout engine:
// glyph order and caret behaviour belong to the device/browser checks.
//
// The querySelector/querySelectorAll below match tag names only, exactly like
// the surface helper; attribute selection is done by walking in the tests.

const ELEMENT = 1;
const TEXT = 3;

function dataName(key) {
  return "data-" + key.replace(/[A-Z]/gu, letter => "-" + letter.toLowerCase());
}

function isAncestor(ancestor, node) {
  for (let current = node.parentNode; current; current = current.parentNode) {
    if (current === ancestor) return true;
  }
  return false;
}

function childOf(ancestor, node) {
  let current = node;
  while (current.parentNode !== ancestor) current = current.parentNode;
  return current;
}

function pathFromRoot(node) {
  const path = [];
  for (let current = node; current.parentNode; current = current.parentNode) path.push(current);
  return path.reverse();
}

function documentOrder(a, b) {
  const pathA = pathFromRoot(a);
  const pathB = pathFromRoot(b);
  const shared = Math.min(pathA.length, pathB.length);
  for (let index = 0; index < shared; index += 1) {
    if (pathA[index] !== pathB[index]) {
      return pathA[index].parentNode.childNodes.indexOf(pathA[index])
        < pathB[index].parentNode.childNodes.indexOf(pathB[index]) ? -1 : 1;
    }
  }
  return pathA.length < pathB.length ? -1 : 1;
}

export function comparePoints(nodeA, offsetA, nodeB, offsetB) {
  if (nodeA === nodeB) return Math.sign(offsetA - offsetB);
  if (isAncestor(nodeA, nodeB)) {
    const index = nodeA.childNodes.indexOf(childOf(nodeA, nodeB));
    return offsetA <= index ? -1 : 1;
  }
  if (isAncestor(nodeB, nodeA)) return -comparePoints(nodeB, offsetB, nodeA, offsetA);
  return documentOrder(nodeA, nodeB);
}

function nodeLength(node) {
  return node.nodeType === TEXT ? node.data.length : node.childNodes.length;
}

function intersects(range, node) {
  const beforeEnd = comparePoints(range.startContainer, range.startOffset, node, nodeLength(node)) < 0;
  const afterStart = comparePoints(range.endContainer, range.endOffset, node, 0) > 0;
  return beforeEnd && afterStart;
}

function escapeText(value) {
  return value.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
}

const attrRank = ["dir", "lang", "class", "role"];

export function serialize(node) {
  if (node.nodeType === TEXT) return escapeText(node.data);
  const names = [...node.attributes.keys()].sort((a, b) => {
    const ia = attrRank.indexOf(a);
    const ib = attrRank.indexOf(b);
    if (ia !== -1 || ib !== -1) return (ia === -1 ? 99 : ia) - (ib === -1 ? 99 : ib);
    return a < b ? -1 : a > b ? 1 : 0;
  });
  const attrs = names.map(name => ` ${name}="${escapeText(node.attributes.get(name)).replaceAll('"', "&quot;")}"`).join("");
  const children = node.childNodes.map(serialize).join("");
  return `<${node.localName}${attrs}>${children}</${node.localName}>`;
}

export function copiedText(root, select) {
  const document = root.ownerDocument;
  const selection = document.getSelection();
  selection.removeAllRanges();
  const range = document.createRange();
  select(range);
  selection.addRange(range);
  const store = new Map();
  const event = {
    type: "copy",
    clipboardData: {
      setData: (type, value) => { store.set(type, String(value)); },
      getData: type => store.get(type) ?? "",
    },
    preventDefault() { this.defaultPrevented = true; },
    defaultPrevented: false,
  };
  root.dispatchEvent(event);
  selection.removeAllRanges();
  return store.get("text/plain") ?? "";
}

export function createHost() {
  const listeners = new WeakMap();

  function addListener(target, type, fn) {
    let types = listeners.get(target);
    if (!types) listeners.set(target, types = new Map());
    let set = types.get(type);
    if (!set) types.set(type, set = new Set());
    set.add(fn);
  }

  function dispatch(target, event) {
    for (let node = target; node; node = node.parentNode) {
      const set = listeners.get(node)?.get(event.type);
      if (!set) continue;
      for (const fn of set) fn(event);
    }
  }

  function queryAll(root, selector) {
    const names = new Set(selector.split(",").map(part => part.trim()));
    const found = [];
    const walk = node => {
      for (const child of node.childNodes) {
        if (child.nodeType === ELEMENT && names.has(child.localName)) found.push(child);
        if (child.childNodes) walk(child);
      }
    };
    walk(root);
    return found;
  }

  function attach(parent, node) {
    if (node.parentNode) {
      const siblings = node.parentNode.childNodes;
      siblings.splice(siblings.indexOf(node), 1);
    }
    node.parentNode = parent;
    parent.childNodes.push(node);
  }

  const selection = {
    ranges: [],
    get rangeCount() { return this.ranges.length; },
    get isCollapsed() {
      const range = this.ranges[0];
      return !range || (range.startContainer === range.endContainer && range.startOffset === range.endOffset);
    },
    get anchorNode() { return this.ranges[0]?.startContainer ?? null; },
    get focusNode() { return this.ranges[0]?.endContainer ?? null; },
    getRangeAt(index) { return this.ranges[index]; },
    removeAllRanges() { this.ranges = []; },
    addRange(range) { this.ranges = [range]; },
  };

  const document = {
    nodeType: 9,
    childNodes: [],
    parentNode: null,
    createElement(tag) { return createElement(tag); },
    createTextNode(data) { return createText(data); },
    createRange() { return createRange(); },
    getSelection() { return selection; },
    addEventListener(type, fn) { addListener(document, type, fn); },
    removeEventListener(type, fn) { listeners.get(document)?.get(type)?.delete(fn); },
    querySelector(selector) { return queryAll(document, selector)[0] ?? null; },
    querySelectorAll(selector) { return queryAll(document, selector); },
    append(...nodes) { for (const node of nodes) attach(document, node); },
  };
  document.ownerDocument = document;

  function createRange() {
    return {
      startContainer: null,
      startOffset: 0,
      endContainer: null,
      endOffset: 0,
      setStart(node, offset) { this.startContainer = node; this.startOffset = offset; },
      setEnd(node, offset) { this.endContainer = node; this.endOffset = offset; },
      selectNodeContents(node) {
        this.setStart(node, 0);
        this.setEnd(node, nodeLength(node));
      },
      intersectsNode(node) { return intersects(this, node); },
    };
  }

  function createText(data) {
    return {
      nodeType: TEXT,
      data: String(data),
      childNodes: [],
      parentNode: null,
      ownerDocument: document,
      get length() { return this.data.length; },
    };
  }

  function elementTextContent(el) {
    const parts = [];
    const walk = node => {
      for (const child of node.childNodes) {
        if (child.nodeType === TEXT) parts.push(child.data);
        else walk(child);
      }
    };
    walk(el);
    return parts.join("");
  }

  function createElement(tag) {
    const el = {
      nodeType: ELEMENT,
      localName: tag.toLowerCase(),
      childNodes: [],
      parentNode: null,
      ownerDocument: document,
      attributes: new Map(),
      style: {},
      setAttribute(name, value) { this.attributes.set(name, String(value)); },
      getAttribute(name) { return this.attributes.has(name) ? this.attributes.get(name) : null; },
      append(...nodes) { for (const node of nodes) attach(el, node); },
      replaceChildren(...nodes) {
        for (const child of [...el.childNodes]) {
          el.childNodes.splice(el.childNodes.indexOf(child), 1);
          child.parentNode = null;
        }
        for (const node of nodes) attach(el, node);
      },
      contains(node) {
        for (let current = node; current; current = current.parentNode) {
          if (current === el) return true;
        }
        return false;
      },
      dispatchEvent(event) { dispatch(el, event); },
      addEventListener(type, fn) { addListener(el, type, fn); },
      removeChild(child) {
        el.childNodes.splice(el.childNodes.indexOf(child), 1);
        child.parentNode = null;
        return child;
      },
      querySelector(selector) { return queryAll(el, selector)[0] ?? null; },
      querySelectorAll(selector) { return queryAll(el, selector); },
    };
    Object.defineProperties(el, {
      dir: {
        get() { return el.getAttribute("dir") ?? ""; },
        set(value) { el.setAttribute("dir", value); },
      },
      lang: {
        get() { return el.getAttribute("lang") ?? ""; },
        set(value) { el.setAttribute("lang", value); },
      },
      className: {
        get() { return el.getAttribute("class") ?? ""; },
        set(value) { el.setAttribute("class", value); },
      },
      textContent: {
        get() { return elementTextContent(el); },
        set(value) { el.replaceChildren(document.createTextNode(String(value))); },
      },
      firstChild: { get() { return el.childNodes[0] ?? null; } },
      lastElementChild: {
        get() {
          for (let index = el.childNodes.length - 1; index >= 0; index -= 1) {
            if (el.childNodes[index].nodeType === ELEMENT) return el.childNodes[index];
          }
          return null;
        },
      },
    });
    el.classList = {
      add(...names) {
        const current = new Set(el.className.split(/\s+/u).filter(Boolean));
        for (const name of names) current.add(name);
        el.className = [...current].join(" ");
      },
    };
    el.dataset = new Proxy({}, {
      get(_target, key) {
        if (typeof key !== "string") return undefined;
        const value = el.getAttribute(dataName(key));
        return value === null ? undefined : value;
      },
      set(_target, key, value) {
        el.setAttribute(dataName(key), value);
        return true;
      },
    });
    if (tag === "table") {
      el.insertRow = () => {
        const row = document.createElement("tr");
        el.append(row);
        return row;
      };
    }
    if (tag === "tr") {
      el.insertCell = () => {
        const cell = document.createElement("td");
        el.append(cell);
        return cell;
      };
    }
    return el;
  }

  const window = {
    document,
    dispatchEvent() {},
    addEventListener() {},
  };
  const body = document.createElement("body");
  const main = document.createElement("main");
  document.append(body);
  body.append(main);
  return { document, window, main };
}

// Test helpers: walk the tree and locate nodes by predicate (mirrors the
// surface workspace test's find()).
export function walk(node, visit) {
  for (const child of node.childNodes) {
    if (child.nodeType === ELEMENT) { visit(child); walk(child, visit); }
  }
}

export function find(root, predicate) {
  const found = [];
  walk(root, node => { if (predicate(node)) found.push(node); });
  return found;
}

export function click(node) {
  node.dispatchEvent({ type: "click", preventDefault() {}, target: node });
}

export function submit(node) {
  node.dispatchEvent({ type: "submit", preventDefault() {}, target: node });
}
