// File editor on the T34 choice (CodeMirror 6). The engine only edits an LF
// view of the text. This module owns the logical bytes: BOM, original line
// terminators and invalid-UTF-8 refusal. Save emits one KCP command.

const fileDecoder = new TextDecoder("utf-8", { fatal: true });
const fileEncoder = new TextEncoder();

export function decodeFile(bytes) {
  const bom = bytes.length >= 3 && bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf;
  const text = fileDecoder.decode(bom ? bytes.subarray(3) : bytes);
  const lines = [];
  const terminators = [];
  const parts = text.split(/(\r\n|\r|\n)/u);
  for (let index = 0; index < parts.length; index += 2) {
    lines.push(parts[index]);
    terminators.push(parts[index + 1] ?? "");
  }
  return { bom, lines, terminators, view: lines.join("\n") };
}

function dominant(terminators) {
  const counts = new Map();
  for (const value of terminators) if (value) counts.set(value, (counts.get(value) ?? 0) + 1);
  let best = "\n";
  let most = 0;
  for (const [value, count] of counts) if (count > most) { best = value; most = count; }
  return best;
}

// Rebuild bytes from the edited LF view. Lines in the unchanged prefix and
// suffix keep their original terminator; edited lines use the dominant one.
// A view's last line never owns a terminator: the preceding line does. This
// matters when an originally unterminated line gains or loses a following line.
export function encodeFile(original, view) {
  const lines = view.split("\n");
  const old = original.lines;
  const fallback = dominant(original.terminators);
  let head = 0;
  while (head < lines.length && head < old.length && lines[head] === old[head]) head++;
  let tail = 0;
  while (tail < lines.length - head && tail < old.length - head &&
         lines[lines.length - 1 - tail] === old[old.length - 1 - tail]) tail++;
  let text = "";
  for (let index = 0; index < lines.length; index++) {
    const last = index === lines.length - 1;
    let preserved = "";
    if (index < head) preserved = original.terminators[index];
    else if (index >= lines.length - tail) preserved = original.terminators[old.length - (lines.length - index)];
    const terminator = last ? "" : preserved || fallback;
    text += lines[index] + terminator;
  }
  const body = fileEncoder.encode(text);
  if (!original.bom) return body;
  const out = new Uint8Array(body.length + 3);
  out.set([0xef, 0xbb, 0xbf]);
  out.set(body, 3);
  return out;
}

export function toBase64(bytes) {
  let binary = "";
  for (let index = 0; index < bytes.length; index += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(index, index + 0x8000));
  }
  return btoa(binary);
}

export function fromBase64(value) {
  return Uint8Array.from(atob(value), character => character.charCodeAt(0));
}

// `cm` is vendor/codemirror.js. Code is LTR; the engine resolves embedded
// RTL runs and visual caret movement.
// `nonce` admits CodeMirror's injected styles under a host CSP.
export function codemirrorEngine(cm, label = "עורך קוד", nonce) {
  return {
    create(parent, doc, onChange) {
      const view = new cm.EditorView({
        doc,
        parent,
        extensions: [
          // Do not set EditorState.lineSeparator. The default normalizer
          // turns CRLF and CR into LF. Forcing "\n" splits only on LF and
          // leaves a pasted CR in the line, so a later save writes CR+CRLF.
          ...(nonce ? [cm.EditorView.cspNonce.of(nonce)] : []),
          cm.drawSelection(), cm.history(), cm.keymap.of([...cm.defaultKeymap, ...cm.historyKeymap]),
          cm.EditorView.contentAttributes.of({ "aria-label": label, dir: "ltr" }),
          cm.EditorView.updateListener.of(update => { if (update.docChanged) onChange(); }),
        ],
      });
      return {
        view,
        getText: () => view.state.doc.toString(),
        setText: text => view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } }),
        destroy: () => view.destroy(),
      };
    },
  };
}

let editorCounter = 0;

export function openEditor(root, { path, content_base64, bytes = fromBase64(content_base64), engine, send, project_id, expected_rev = 0, schema = "0.0", opId }) {
  const document = root.ownerDocument;
  const original = decodeFile(bytes);
  let revision = expected_rev;
  let current = original;
  const container = document.createElement("section");
  container.className = "surface-editor";
  container.dataset.path = path;
  const host = document.createElement("div");
  host.dir = "ltr";
  container.append(host);
  root.append(container);
  const handle = engine.create(host, original.view, () => {});

  function save() {
    const next = encodeFile(current, handle.getText());
    const command = {
      jsonrpc: "2.0",
      id: `editor-${++editorCounter}`,
      method: "workspace.file.write",
      params: {
        op_id: opId?.() ?? `edit-${Date.now()}-${editorCounter}`,
        project_id,
        expected_rev: revision,
        schema,
        path,
        content_base64: toBase64(next),
      },
    };
    send?.(command);
    return { bytes: next, command };
  }

  return {
    save,
    text: () => handle.getText(),
    view: () => handle.view,
    bytes: () => encodeFile(current, handle.getText()),
    // The daemon's accepted write moves the revision; the next save builds on it.
    accepted(rev, savedBytes) {
      revision = rev;
      current = decodeFile(savedBytes);
    },
    dispose() { handle.destroy(); container.parentNode?.removeChild?.(container); },
  };
}
