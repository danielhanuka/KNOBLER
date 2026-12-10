import { renderBlock } from "./render.js";
import { openEditor } from "./editor.js";
import { mountReview } from "./review.js";
import { depths, explainThis, mountLesson } from "../academy/academy.js";

export { depths, explainThis, mountLesson };

export function mount(root, { catalog, onEvent, send } = {}) {
  const document = root.ownerDocument;
  root.classList.add("knobler-surface");
  let rendered = [];

  function configure({ locale = "he", theme = "system", textScale = 1, reducedMotion = false } = {}) {
    root.lang = locale;
    root.dir = "rtl";
    root.dataset.theme = ["light", "dark"].includes(theme) ? theme : "system";
    root.dataset.reducedMotion = String(Boolean(reducedMotion));
    root.style.fontSize = Number.isFinite(textScale) && textScale > 0 ? `${textScale}em` : "1em";
  }

  function render(blocks) {
    const next = blocks.map(block => renderBlock(document, block));
    root.replaceChildren(...next.map(block => block.element));
    rendered = next;
  }

  function receive(message) {
    if (message?.error) {
      const kind = message.error.data?.kind;
      const entry = Object.hasOwn(catalog?.errors ?? {}, kind)
        ? catalog.errors[kind]
        : catalog?.errors?.invalid;
      if (entry) {
        const error = renderBlock(document, {
          surface: "chat",
          logical: [entry.happened, entry.preserved, entry.next].join("\n"),
        });
        error.element.setAttribute("role", "alert");
        rendered.push(error);
        root.append(error.element);
      }
    }
    onEvent?.(message);
  }

  function copy(event) {
    const selection = document.getSelection();
    if (!event.clipboardData || !selection?.rangeCount || selection.isCollapsed ||
        !root.contains(selection.anchorNode) || !root.contains(selection.focusNode)) return;

    const range = selection.getRangeAt(0);
    const sources = [];
    for (const { element, logical, fragments } of rendered) {
      if (!range.intersectsNode(element)) continue;
      let start;
      let end;
      for (const { node, offset } of fragments) {
        if (!range.intersectsNode(node)) continue;
        const from = node === range.startContainer ? range.startOffset : 0;
        const to = node === range.endContainer ? range.endOffset : node.length;
        if (from === to) continue;
        start ??= offset + from;
        end = offset + to;
      }
      if (start === undefined) continue;
      const first = fragments[0];
      const last = fragments.at(-1);
      if (start === first.offset) start = 0;
      if (end === last.offset + last.node.length) end = logical.length;
      sources.push(logical.slice(start, end));
    }

    if (sources.length) {
      event.clipboardData.setData("text/plain", sources.join("\n"));
      event.preventDefault();
    }
  }

  // Interactive panes are appended after render(); render() replaces them.
  // Their logical blocks join the same copy registry as ordinary rendered blocks.
  function registerCopy(block) {
    rendered.push(block);
    return () => {
      const index = rendered.indexOf(block);
      if (index !== -1) rendered.splice(index, 1);
    };
  }
  const review = options => mountReview(root, { send, registerCopy, ...options });
  const editor = options => openEditor(root, { send, ...options });
  const academy = options => mountLesson(root, { send, registerCopy, ...options });
  const explain = (event, { force = true, ...options } = {}) =>
    explainThis({ send, ...options }, event, { force });

  configure();
  document.addEventListener("copy", copy);
  return { configure, render, receive, send, review, editor, academy, explain, dispose: () => document.removeEventListener("copy", copy) };
}
