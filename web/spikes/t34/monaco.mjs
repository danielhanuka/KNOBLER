import * as monaco from "monaco-editor/esm/vs/editor/editor.main.js";

self.MonacoEnvironment = {
  getWorker: () => new Worker(new URL("./editor.worker.js", import.meta.url), { type: "module" })
};

export function mount(parent, value, changed, selected) {
  const editor = monaco.editor.create(parent, {
    value,
    language: "plaintext",
    ariaLabel: "עורך קוד",
    automaticLayout: true,
    minimap: { enabled: false },
    emptySelectionClipboard: false
  });
  editor.onDidChangeModelContent(changed);
  editor.onDidChangeCursorSelection(selected);
  return {
    text: () => editor.getValue(),
    selection: () => {
      const model = editor.getModel();
      const range = editor.getSelection();
      return {
        anchor: model.getOffsetAt(range.getSelectionStart()),
        head: model.getOffsetAt(range.getPosition()),
        x: editor.getScrolledVisiblePosition(range.getPosition())?.left
      };
    },
    dispose: () => {
      const model = editor.getModel();
      editor.dispose();
      model.dispose();
    }
  };
}
