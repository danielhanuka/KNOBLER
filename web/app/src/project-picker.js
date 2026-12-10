// Project picker: open a local Git repository by path through the daemon's
// `project.create` root (T99). The project id is the Mac app's identity: the same
// id names the same project, so an existing project is read, never re-created.

export const PICKER_TEXT = {
  empty: [
    "לא הוזן נתיב למאגר.",
    "לא נפתח פרויקט ושום דבר לא השתנה.",
    "יש להזין נתיב מלא של תיקיית מאגר Git מקומי, למשל /Users/me/project.",
  ].join("\n"),
  relative: [
    "הנתיב אינו מלא.",
    "לא נפתח פרויקט ושום דבר לא השתנה.",
    "יש להזין נתיב מלא שמתחיל ב־/.",
  ].join("\n"),
  notRepository: [
    "הנתיב שהוזן אינו מאגר Git.",
    "לא נפתח פרויקט והמאגר לא שונה.",
    "יש לבחור את התיקייה הראשית של מאגר Git מקומי ולנסות שוב.",
  ].join("\n"),
  otherRepository: [
    "הפרויקט כבר פתוח על מאגר אחר, והנתיב שהוזן אינו המאגר שלו.",
    "לא נפתח פרויקט ושום דבר לא השתנה.",
    "יש להזין את נתיב המאגר של הפרויקט הקיים, או לבחור מזהה פרויקט אחר.",
  ].join("\n"),
  unavailable: [
    "לא ניתן היה לפתוח את הפרויקט כרגע.",
    "לא נעשה שינוי בפרויקט או במאגר.",
    "יש לבדוק שהשירות המקומי פועל, ולנסות שוב.",
  ].join("\n"),
};

const trimSlash = (p) => (p.length > 1 ? p.replace(/\/+$/u, "") : p);
const text = (key, path) => ({ text: PICKER_TEXT[key], path });

/** Cheap local check before the daemon (which remains the authority). */
export function checkPath(raw) {
  const path = typeof raw === "string" ? raw.trim() : "";
  if (!path) return text("empty");
  if (!path.startsWith("/")) return text("relative", path);
  return null;
}

function failure(error, path) {
  const kind = error?.data?.kind ?? "";
  if (kind === "invalid") return text("notRepository", path);
  if (kind === "stale_revision") return null; // already registered: handled by the caller
  return text("unavailable", path);
}

/**
 * Open `root` as project `projectId`. Resolves `{ok:true, project, rev}` with the
 * daemon's own project record, or `{ok:false, error:{text}}` in Hebrew.
 */
export async function openProject({ request, projectId, root, name, opId }) {
  const bad = checkPath(root);
  if (bad) return { ok: false, error: bad };
  if (typeof projectId !== "string" || !projectId) return { ok: false, error: text("unavailable") };
  const path = root.trim();
  let existing = false;
  try {
    await request("project.create", {
      project_id: projectId,
      ...(opId ? { op_id: opId } : {}),
      payload: { root: path, ...(name ? { name } : {}) },
    }, 0);
  } catch (error) {
    const bad = failure(error, path);
    if (bad) return { ok: false, error: bad };
    // stale_revision: the project exists (for example opened from the Mac app).
    existing = true;
  }
  try {
    const result = await request("project.get", { project_id: projectId }, 0);
    const project = result?.project;
    if (!project) return { ok: false, error: text("unavailable", path) };
    // The daemon answers "exists" before it inspects the path, so an existing
    // project is only opened when the path names its own repository.
    const known = project.payload?.root;
    if (existing && (typeof known !== "string" || trimSlash(known) !== trimSlash(path))) {
      return { ok: false, error: text("otherRepository", path) };
    }
    return { ok: true, projectId, project, rev: project.rev, root: project.payload?.root ?? path };
  } catch (error) {
    return { ok: false, error: failure(error, path) ?? text("unavailable", path) };
  }
}

/** Mount the picker form; `onOpen(result)` runs after a successful open. */
export function mountPicker({ document, container, request, projectId, onOpen = () => {}, onError = () => {} }) {
  const form = document.createElement("form");
  form.setAttribute("aria-label", "פתיחת פרויקט");
  const label = document.createElement("label");
  label.textContent = "נתיב למאגר Git מקומי ";
  const input = document.createElement("input");
  input.type = "text";
  input.dir = "ltr";
  input.name = "root";
  input.autocomplete = "off";
  label.append(input);
  const button = document.createElement("button");
  button.type = "submit";
  button.textContent = "פתיחת פרויקט";
  const status = document.createElement("p");
  status.setAttribute("role", "status");
  status.hidden = true;
  form.append(label, button, status);
  container.append(form);

  // Paths and ids are isolated with <bdi dir="ltr">; no bidi controls are written
  // into the copyable text (docs/HEBREW_UX.md rule 5).
  const say = (value, parts = []) => {
    status.hidden = !value;
    status.textContent = value;
    for (const part of parts) {
      status.append(document.createElement("br"));
      status.append(part.label);
      const bdi = document.createElement("bdi");
      bdi.setAttribute("dir", "ltr");
      bdi.textContent = part.value;
      status.append(bdi);
    }
  };
  async function submit(event) {
    event?.preventDefault?.();
    button.disabled = true;
    try {
      const result = await openProject({ request, projectId, root: input.value });
      if (!result.ok) {
        say(result.error.text, result.error.path ? [{ label: "", value: result.error.path }] : []);
        onError(result.error);
      } else {
        say(`הפרויקט נפתח. גרסת פרויקט: ${result.rev}`, [
          { label: "מזהה פרויקט: ", value: result.projectId },
          { label: "מאגר: ", value: result.root },
        ]);
        onOpen(result);
      }
      return result;
    } finally {
      button.disabled = false;
    }
  }
  form.addEventListener("submit", submit);
  return { submit, input, status, form };
}
