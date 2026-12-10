import { EditorView, drawSelection, keymap } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";

export function mount(parent, value, changed, selected) {
  const view = new EditorView({
    doc: value,
    parent,
    extensions: [
      drawSelection(), history(), keymap.of([...defaultKeymap, ...historyKeymap]),
      EditorView.contentAttributes.of({ "aria-label": "עורך קוד", dir: "ltr" }),
      EditorView.updateListener.of(update => {
        if (update.docChanged) changed();
        if (update.selectionSet) selected();
      })
    ]
  });
  return {
    text: () => view.state.doc.toString(),
    selection: () => {
      const { anchor, head } = view.state.selection.main;
      const position = view.coordsAtPos(head, view.state.selection.main.assoc);
      return { anchor, head, x: position?.left };
    },
    dispose: () => view.destroy()
  };
}
