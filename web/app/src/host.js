// Browser host: one workspace, the loopback client, and Surface Kit (T33).
// Typed KCP errors are rendered from the shared Hebrew catalog.
import catalog from "../../../fixtures/hebrew/messages.json" with { type: "json" };
import { mount as mountSurface } from "../../surface/src/index.js";
import { createKcpClient } from "./kcp-client.js";
import { createProjection } from "./projection.js";
import { startWorkspace } from "./tab-reuse.js";

const encoder = new TextEncoder();
const STORAGE_PREFIX = "knobler-client:";

export function storageKey(projectId) {
  return `${STORAGE_PREFIX}${projectId}`;
}

export function loadCursor(storage, projectId) {
  if (!storage) return { seq: 0, taskId: null, entities: [] };
  try {
    const parsed = JSON.parse(storage.getItem(storageKey(projectId)) ?? "");
    if (!parsed || !Number.isSafeInteger(parsed.seq) || parsed.seq < 0) {
      return { seq: 0, taskId: null, entities: [] };
    }
    return {
      seq: parsed.seq,
      taskId: typeof parsed.taskId === "string" ? parsed.taskId : null,
      entities: Array.isArray(parsed.entities) ? parsed.entities : [],
    };
  } catch {
    return { seq: 0, taskId: null, entities: [] };
  }
}

function isolatesFor(logical, value) {
  const start = logical.indexOf(value);
  if (start < 0 || /[\r\n\t]/u.test(value)) return [];
  const startUtf8 = encoder.encode(logical.slice(0, start)).length;
  const endUtf8 = startUtf8 + encoder.encode(value).length;
  if (endUtf8 <= startUtf8) return [];
  return [{ start_utf8: startUtf8, end_utf8: endUtf8 }];
}

// Connection and storage states are not KCP errors, so the shared catalog has no
// text for them. Each says what happened, what was kept and what to do next.
export const STATUS_TEXT = {
  connecting:
    "מתבצע חיבור לשירות המקומי. תוכן שמוצג לפני סיום החיבור עשוי להיות לא עדכני.",
  reconnecting: [
    "אין כרגע חיבור לשירות המקומי.",
    "התוכן המוצג נשמר, אך ייתכן שאינו עדכני.",
    "מתבצע ניסיון חיבור מחדש. אם החיבור לא חוזר, יש להריץ kn web ולפתוח את הכתובת שתוצג.",
  ].join("\n"),
  stalled: [
    "לא ניתן להציג את אחד העדכונים, והסנכרון נעצר.",
    "העדכונים שכבר הוצגו נשמרו, ושום עדכון לא דולג.",
    "יש לרענן את הדף. אם התקלה חוזרת, יש להריץ kn web ולפתוח את הכתובת שתוצג.",
  ].join("\n"),
  storage: [
    "הדפדפן לא הצליח לשמור את מיקום הסנכרון.",
    "התוכן המוצג והמצב בשירות המקומי לא נפגעו.",
    "יש לבדוק את הגדרות האחסון של הדפדפן. עד אז, רענון הדף עשוי לטעון שוב עדכונים קודמים.",
  ].join("\n"),
};

function statusBlock(logical) {
  return { surface: "chat", logical, isolates: isolatesFor(logical, "kn web") };
}

function browserStorage() {
  try {
    return globalThis.localStorage;
  } catch {
    return null; // the browser blocks site storage
  }
}

/** Hebrew chrome plus the chat and diff blocks Surface Kit already knows. */
export function viewBlocks(projection, messages = catalog) {
  const blocks = [];
  const taskId = projection.taskId;
  if (taskId) {
    const label = messages?.terms?.task?.label ?? "משימה";
    const logical = `${label}: ${taskId}`;
    blocks.push({ surface: "chat", logical, isolates: isolatesFor(logical, taskId) });
  }
  const plan = projection.planRevision?.();
  if (plan) {
    const label = messages?.terms?.plan_revision?.label ?? "גרסת תוכנית";
    const logical = `${label}: ${plan.rev}`;
    blocks.push({ surface: "chat", logical, isolates: isolatesFor(logical, String(plan.rev)) });
  }
  blocks.push(...projection.blocks());
  return blocks;
}

export async function bootClient({
  root,
  endpoint,
  token,
  projectId,
  workspace = "default",
  timeoutMs,
  Channel,
  onFocusRequest,
  onSession = () => {},
  onApplied = () => {},
  messages = catalog,
  mount = mountSurface,
  storage = browserStorage(),
  WebSocketImpl,
  schedule,
  cancelSchedule,
  pageOrigin,
  backoffMs,
} = {}) {
  const transport = { pageOrigin, WebSocketImpl, schedule, cancelSchedule, backoffMs };
  let session = { endpoint, token, projectId };
  const saved = loadCursor(storage, projectId);
  let projection = createProjection(saved);
  let surface, client, probe, owner = false;
  let storageFailed = false;

  function redraw() {
    if (!surface) return;
    const status = [];
    const connection = STATUS_TEXT[client?.state];
    if (connection) status.push(statusBlock(connection));
    if (storageFailed) status.push(statusBlock(STATUS_TEXT.storage));
    surface.render([...status, ...viewBlocks(projection, messages)]);
    for (let i = 0; i < status.length; i++) root.childNodes?.[i]?.setAttribute("role", "status");
  }

  function persist() {
    if (!storage) return;
    let failed = false;
    try {
      storage.setItem(storageKey(session.projectId),
        JSON.stringify({ seq: client.lastSeq, ...projection.snapshot() }));
    } catch {
      failed = true;
    }
    if (failed !== storageFailed) {
      storageFailed = failed;
      redraw();
    }
  }

  const showError = (error) => surface?.receive({
    error: { message: error.message, data: error.data ?? { kind: "invalid" } },
  });

  // Callbacks of a replaced client are ignored.
  function createSessionClient(next, initialSeq) {
    let mine;
    const current = () => mine === client;
    mine = createKcpClient({
      ...transport, ...next, initialSeq,
      persistSeq: () => { if (current()) persist(); },
      onState: () => { if (current()) redraw(); },
      onEvent(event) {
        if (!current()) return;
        if (projection.apply(event)) onApplied(event, projection);
        redraw();
      },
      onEventError() {}, // the "stalled" state carries the message
      onError(error) { if (current()) showError(error); },
      onSnapshotRequired(seq) {
        if (!current()) return;
        // Nothing local to discard: report it instead of looping.
        if (seq === 0) return showError({ message: "snapshot_required", data: { kind: "snapshot_required" } });
        // The cached cursor is unusable. The daemon owns the state, so drop the
        // cached projection and replay from the beginning.
        projection = createProjection();
        mine.adoptSeq(0);
        redraw();
      },
    });
    return mine;
  }

  function switchTo(next) {
    const sameProject = next.projectId === session.projectId;
    const cached = sameProject ? { seq: client.lastSeq } : loadCursor(storage, next.projectId);
    const replacement = createSessionClient(next, cached.seq);
    const old = client;
    client = replacement;
    session = next;
    if (!sameProject) projection = createProjection(cached);
    old.close();
    redraw();
    client.connect();
    onSession(next);
  }

  /** A second open handed over its session (new token or another project). */
  function adoptSession(next) {
    const fields = ["endpoint", "token", "projectId"];
    if (!fields.every((key) => typeof next?.[key] === "string" && next[key])) return;
    const unchanged = fields.every((key) => next[key] === session[key]);
    if (unchanged && ["idle", "connecting", "live"].includes(client.state)) return;
    const wanted = { endpoint: next.endpoint, token: next.token, projectId: next.projectId };
    probe?.close();
    probe = null;
    try {
      // Never trade a working session for an unproven one (an old address from
      // history, for example): switch only after the daemon accepts it, in every state.
      const trial = createKcpClient({
        ...transport, ...wanted,
        initialSeq: wanted.projectId === session.projectId
          ? client.lastSeq : loadCursor(storage, wanted.projectId).seq,
        onState(state) {
          if (probe !== trial || state === "connecting") return;
          probe = null;
          trial.close();
          if (state === "live" || state === "snapshot_required") switchTo(wanted);
        },
      });
      probe = trial;
      trial.connect();
    } catch {
      // A refused endpoint keeps the running session.
    }
  }

  // Throws on a missing token or refused endpoint; being async, boot sees a rejection.
  client = createSessionClient(session, saved.seq);
  surface = mount(root, {
    catalog: messages,
    send(command) {
      const params = command?.params ?? {};
      return client.request(command.method, params, params.expected_rev ?? 0);
    },
  });
  if (projection.size) redraw();
  const claim = await startWorkspace(() => {
    owner = true;
    client.connect();
    return client;
  }, { workspace, timeoutMs, Channel, onFocusRequest, handoff: session, onHandoff: adoptSession });
  return {
    reused: claim.reused,
    limitation: claim.limitation ?? null,
    get client() { return owner ? client : null; },
    get projection() { return projection; },
    surface,
    release: claim.release,
  };
}
