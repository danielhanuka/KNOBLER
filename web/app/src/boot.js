// Page entry. The daemon's loopback origin loads this module; the real-browser
// single-tab check is accepted in T20. The chat surface (bootClient) and the
// IDE panes (mountIde) share one KCP client; events flow to both.
import { bootClient } from "./host.js";
import { mountIde } from "./ide.js";
import { mountPicker } from "./project-picker.js";
import { codemirrorEngine } from "../../surface/src/editor.js";
import catalog from "../../../fixtures/hebrew/messages.json" with { type: "json" };

const params = new URLSearchParams(globalThis.location?.search ?? "");
const root = globalThis.document?.querySelector("#workspace");
const ideRoot = globalThis.document?.querySelector("#ide");
const notice = globalThis.document?.querySelector("#notice");

function show(text) {
  if (!notice) return;
  notice.hidden = false;
  notice.textContent = text;
}

if (root) {
  const projectId = params.get("project") ?? "demo";
  // One named workspace for the whole browser profile, not one tab per project.
  const workspace = params.get("workspace") ?? "default";
  const workspaceId = globalThis.document?.querySelector("#workspace-id");
  if (workspaceId) workspaceId.textContent = workspace;

  let ide = null;
  const earlyEvents = [];
  bootClient({
    root,
    endpoint: params.get("endpoint") ?? "ws://127.0.0.1:47833/kcp",
    token: params.get("token") ?? "",
    projectId,
    workspace,
    // Keep the address current so a reload uses the handed-over session.
    onSession(session) {
      const url = new URL(globalThis.location.href);
      url.searchParams.set("endpoint", session.endpoint);
      url.searchParams.set("token", session.token);
      url.searchParams.set("project", session.projectId);
      globalThis.history?.replaceState(null, "", url);
    },
    // The IDE's activity and Kanban panes render the same applied log.
    onApplied(event) {
      if (ide) ide.applyEvent(event);
      else earlyEvents.push(event);
    },
  }).then(async (app) => {
    if (app.limitation) show(app.limitation);
    if (ideRoot && app.client) {
      // CodeMirror is loaded only once the IDE actually mounts: it touches the
      // DOM at module scope, which a refused boot must not do.
      const cm = await import("../../surface/vendor/codemirror.js");
      ide = mountIde({
        document: globalThis.document,
        container: ideRoot,
        request: (method, params) => app.client.request(method, params ?? {}),
        surface: app.surface,
        projectId,
        rootPath: params.get("root") ?? "",
        engine: codemirrorEngine(cm),
        catalog,
      });
      for (const event of earlyEvents) ide.applyEvent(event);
    }
    earlyEvents.length = 0;
    const pickerRoot = globalThis.document?.querySelector("#picker");
    if (pickerRoot && app.client) {
      mountPicker({
        document: globalThis.document,
        container: pickerRoot,
        request: (method, p, rev) => app.client.request(method, p ?? {}, rev ?? 0),
        projectId,
      });
    }
  }).catch(() => {
    show("החיבור המקומי נדחה. דבר לא השתנה. פתחו את הכתובת שהפקודה kn web מציגה.");
  });
}
