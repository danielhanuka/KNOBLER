import { renderBlock } from "./render.js";

// Reviewable agent diff. Hunks are grouped by the plan step that produced
// them; every hunk and group links to the gate output that covered it.
// Decisions leave only as KCP commands through `send`; the view keeps no
// state beyond which hunks the reviewer has marked.

const defaultLabels = {
  accept: "אישור",
  reject: "דחייה",
  comment: "הערה לסוכן",
  sendComment: "שליחת הערה",
  gate: "פלט הבדיקה",
  step: "שלב",
  unassigned: "שינויים ללא שלב בתוכנית",
  missing: "פלט הבדיקה טרם התקבל",
};

let reviewCounter = 0;

export function mountReview(root, { review, send, project_id, expected_rev = 0, schema = "0.0", opId, labels = {}, registerCopy = () => () => {} }) {
  const document = root.ownerDocument;
  const text = { ...defaultLabels, ...labels };
  const outputs = new Map(Object.entries(review.gate_outputs ?? {}));
  const decisions = new Map();
  const hunkViews = new Map();
  const copyDisposers = new Set();
  let gateCopyDisposer = null;
  const container = document.createElement("section");
  container.className = "surface-review";
  const panel = document.createElement("section");
  panel.className = "surface-gate-output";
  panel.setAttribute("role", "region");
  panel.setAttribute("aria-label", text.gate);
  root.append(container);
  root.append(panel);
  let revision = expected_rev;
  let open = null;

  function copyBlock(block) {
    copyDisposers.add(registerCopy(block));
    return block;
  }

  function isolate(parent, value, direction = "auto") {
    const node = document.createElement("bdi");
    node.dir = direction;
    node.className = "surface-isolate";
    node.append(document.createTextNode(value));
    parent.append(node);
  }

  const command = (method, params) => {
    const message = {
      jsonrpc: "2.0",
      id: `review-${++reviewCounter}`,
      method,
      params: { op_id: opId?.() ?? `review-${Date.now()}-${reviewCounter}`, project_id, expected_rev: revision, schema, ...params },
    };
    send?.(message);
    return message;
  };

  function button(label, kind, onClick) {
    const control = document.createElement("button");
    control.className = `surface-action surface-${kind}`;
    control.setAttribute("type", "button");
    control.append(document.createTextNode(label));
    control.addEventListener("click", onClick);
    return control;
  }

  function showOutput(ref) {
    open = ref;
    gateCopyDisposer?.();
    if (gateCopyDisposer) copyDisposers.delete(gateCopyDisposer);
    gateCopyDisposer = null;
    panel.replaceChildren();
    panel.dataset.ref = ref;
    const body = outputs.get(ref);
    if (body === undefined) {
      // Not delivered yet: ask the daemon; the host answers with showGateOutput().
      command("step.gate_output", { gate_ref: ref });
      const note = document.createElement("p");
      note.dir = "auto";
      note.append(document.createTextNode(text.missing));
      panel.append(note);
    } else {
      const block = renderBlock(document, { surface: "code", logical: body });
      panel.append(block.element);
      gateCopyDisposer = registerCopy(block);
      copyDisposers.add(gateCopyDisposer);
    }
    return body;
  }

  function gateLink(ref, label, name) {
    const control = button(label, "gate", () => showOutput(ref));
    if (name !== undefined) {
      control.append(document.createTextNode(": "));
      isolate(control, name);
    }
    return control;
  }

  function decide(hunkId, decision, comment = "") {
    const hunk = review.hunks.find(candidate => candidate.id === hunkId);
    if (!hunk) throw new RangeError(`Unknown hunk ${hunkId}`);
    decisions.set(hunkId, decision);
    const view = hunkViews.get(hunkId);
    if (view) view.dataset.decision = decision;
    return command("step.review_decide", {
      ...(hunk.step_id == null ? {} : { step: hunk.step_id }),
      path: hunk.path,
      hunk_id: hunkId,
      decision,
      comment,
    });
  }

  function comment(hunkId, body) {
    const hunk = review.hunks.find(candidate => candidate.id === hunkId);
    if (!hunk) throw new RangeError(`Unknown hunk ${hunkId}`);
    return command("step.review_comment", {
      ...(hunk.step_id == null ? {} : { step: hunk.step_id }),
      path: hunk.path,
      hunk_id: hunkId,
      comment: body,
    });
  }

  const steps = [...review.steps ?? []];
  const groups = steps.map(item => ({ step: item, hunks: [] }));
  const orphans = [];
  for (const hunk of review.hunks) {
    (groups.find(group => group.step.id === hunk.step_id)?.hunks ?? orphans).push(hunk);
  }
  if (orphans.length) groups.push({ step: null, hunks: orphans });

  for (const { step, hunks } of groups) {
    if (!hunks.length) continue;
    const group = document.createElement("section");
    group.className = "surface-review-group";
    group.dataset.step = step?.id ?? "";
    const title = document.createElement("h3");
    title.dir = "rtl";
    if (step) {
      title.append(document.createTextNode(`${text.step} `));
      isolate(title, step.id, "ltr");
      title.append(document.createTextNode(": "));
      isolate(title, step.title);
    } else {
      title.append(document.createTextNode(text.unassigned));
    }
    group.append(title);
    if (step?.gate) group.append(gateLink(step.gate.output_ref, text.gate, step.gate.name));
    for (const hunk of hunks) {
      const item = document.createElement("article");
      item.className = "surface-hunk";
      item.dataset.hunk = hunk.id;
      item.dataset.path = hunk.path;
      const pathLine = document.createElement("p");
      pathLine.dir = "ltr";
      pathLine.append(document.createTextNode(hunk.path));
      item.append(pathLine);
      const block = renderBlock(document, { surface: "diff", logical: hunk.diff, isolates: hunk.isolates });
      item.append(copyBlock(block).element);
      const ref = hunk.gate_ref ?? step?.gate?.output_ref;
      if (ref) item.append(gateLink(ref, text.gate));
      const field = document.createElement("textarea");
      field.dir = "auto";
      field.setAttribute("aria-label", text.comment);
      field.value = "";
      item.append(field);
      item.append(button(text.accept, "accept", () => decide(hunk.id, "accept", field.value)));
      item.append(button(text.reject, "reject", () => decide(hunk.id, "reject", field.value)));
      item.append(button(text.sendComment, "comment", () => comment(hunk.id, field.value)));
      hunkViews.set(hunk.id, item);
      group.append(item);
    }
    container.append(group);
  }

  return {
    decide,
    comment,
    openGate: showOutput,
    // The host delivers a requested gate output.
    showGateOutput(ref, body) {
      outputs.set(ref, body);
      if (open === ref) showOutput(ref);
    },
    setRevision(rev) { revision = rev; },
    decisions: () => Object.fromEntries(decisions),
    dispose() {
      for (const disposeCopy of copyDisposers) disposeCopy();
      copyDisposers.clear();
      gateCopyDisposer = null;
      container.parentNode?.removeChild?.(container);
      panel.parentNode?.removeChild?.(panel);
    },
  };
}
