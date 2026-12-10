// Offline Mermaid flowchart subset. No script runs and nothing is fetched:
// the source is parsed into nodes and edges and shown as an accessible list.
// Any other diagram type returns null and the caller shows the source.

const NODE = String.raw`([A-Za-z0-9_]+)(?:\[([^\]]*)\]|\(([^)]*)\)|\{([^}]*)\})?`;
const ARROW = String.raw`(?:-{2,}>|-{3,}|-\.+->|={2,}>)(?:\|([^|]*)\|)?`;
const WORDED = String.raw`--\s+([^->]+?)\s+-->`;
const arrowPattern = new RegExp(String.raw`^\s*(?:${ARROW}|${WORDED})\s*`, "u");

export function parseMermaid(source) {
  const lines = source.split(/\r\n|\r|\n/u).map(line => line.trim())
    .filter(line => line && !line.startsWith("%%"));
  const header = /^(?:graph|flowchart)(?:\s+(TD|TB|BT|LR|RL))?$/u.exec(lines[0] ?? "");
  if (!header) return null;
  const nodes = new Map();
  const edges = [];
  const remember = match => {
    const label = match[2] ?? match[3] ?? match[4];
    if (!nodes.has(match[1]) || label !== undefined) nodes.set(match[1], label ?? nodes.get(match[1]) ?? match[1]);
    return match[1];
  };
  for (const line of lines.slice(1)) {
    let rest = line;
    let previous;
    let label;
    for (;;) {
      const nodeMatch = new RegExp(String.raw`^\s*${NODE}`, "u").exec(rest);
      if (!nodeMatch) return null;
      const id = remember(nodeMatch);
      if (previous !== undefined) edges.push({ from: previous, to: id, label });
      const tail = rest.slice(nodeMatch[0].length);
      const arrow = arrowPattern.exec(tail);
      if (!arrow) {
        if (tail.trim()) return null;
        break;
      }
      previous = id;
      label = (arrow[1] ?? arrow[2] ?? "").trim() || undefined;
      rest = tail.slice(arrow[0].length);
    }
  }
  return { direction: header[1] ?? "TD", nodes, edges };
}

export function renderMermaid(document, source, label = "תרשים") {
  const graph = parseMermaid(source);
  if (!graph || graph.nodes.size === 0) return null;
  const figure = document.createElement("figure");
  figure.className = "surface-mermaid";
  figure.setAttribute("role", "group");
  figure.setAttribute("aria-label", label);
  const list = document.createElement("ol");
  list.className = "surface-mermaid-edges";
  const isolate = (parent, text) => {
    const node = document.createElement("bdi");
    node.dir = "auto";
    node.className = "surface-isolate";
    node.append(document.createTextNode(text));
    parent.append(node);
  };
  const connected = new Set();
  for (const edge of graph.edges) {
    connected.add(edge.from).add(edge.to);
    const item = document.createElement("li");
    item.dir = "rtl";
    isolate(item, graph.nodes.get(edge.from));
    item.append(document.createTextNode(" ← "));
    if (edge.label) {
      isolate(item, edge.label);
      item.append(document.createTextNode(" ← "));
    }
    isolate(item, graph.nodes.get(edge.to));
    list.append(item);
  }
  for (const [id, text] of graph.nodes) {
    if (connected.has(id)) continue;
    const item = document.createElement("li");
    item.dir = "rtl";
    isolate(item, text);
    list.append(item);
  }
  figure.append(list);
  return figure;
}
