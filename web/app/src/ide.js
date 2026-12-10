// IDE panes over Surface Kit and the daemon's workspace services.
// Explorer, editor, diff and terminal call workspace.*. Activity and Kanban
// render the same applied event log.

import { mount as mountSurface } from "../../surface/src/index.js";
import { TASK_STATES, activityEntries, kanbanCards, stateOf } from "./board.js";
import { readFileBytes, writeFileBase64 } from "./workspace.js";

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function label(catalog, key, fallback) {
  return catalog?.terms?.[key]?.label ?? fallback;
}

function isolate(document, value, direction = "ltr") {
  const node = document.createElement("bdi");
  node.dir = direction;
  node.append(document.createTextNode(value));
  return node;
}

function button(document, text, action) {
  const node = document.createElement("button");
  node.type = "button";
  node.dataset.action = action;
  node.append(document.createTextNode(text));
  return node;
}

function joinPath(dir, name) {
  return dir ? `${dir}/${name}` : name;
}

export function mountIde({
  document,
  container,
  request,
  surface,
  projectId,
  rootPath = "",
  engine,
  catalog,
  mount = mountSurface,
}) {
  const events = [];
  const entities = new Map();
  const seen = new Set();
  let editorSurface = null;
  let editorHandle = null;
  let editorPath = "";
  let reviewSurface = null;
  let reviewHandle = null;
  let terminalId = null;
  let terminalFrom = 0;
  let terminalTimer = null;
  let treeTicket = 0;
  let searchTicket = 0;
  let openTicket = 0;
  let hunksTicket = 0;
  let terminalTicket = 0;
  let disposed = false;

  container.replaceChildren();
  container.className = "ide";

  const status = document.createElement("p");
  status.dataset.role = "ide-status";
  status.setAttribute("role", "status");
  container.append(status);

  function setStatus(text, name) {
    status.textContent = text;
    if (name) container.dataset[name] = text ? "yes" : "";
  }

  function report(error) {
    const kind = error?.data?.kind ?? "invalid";
    surface?.receive?.({ error: { message: error?.message ?? kind, data: { kind } } });
    const entry = Object.hasOwn(catalog?.errors ?? {}, kind)
      ? catalog.errors[kind]
      : catalog?.errors?.invalid;
    setStatus(entry ? [entry.happened, entry.preserved, entry.next].join(" ") : kind);
  }

  async function call(method, params) {
    for (let attempt = 0; attempt < 50; attempt++) {
      try {
        return await request(method, params);
      } catch (error) {
        if (disposed) throw error;
        if (error?.message !== "not connected" && error?.message !== "disconnected") throw error;
        await wait(50);
      }
    }
    throw Object.assign(new Error("not connected"), { data: { kind: "invalid" } });
  }

  const explorer = pane("explorer", "סייר");
  const editorPane = pane("editor", "עורך");
  const diffPane = pane("diff", label(catalog, "diff", "השוואת שינויים"));
  const terminalPane = pane("terminal", label(catalog, "terminal", "מסוף"));
  const activityPane = pane("activity", "פעילות");
  const kanbanPane = pane("kanban", "לוח");

  function pane(name, title) {
    const section = document.createElement("section");
    section.dataset.pane = name;
    const heading = document.createElement("h2");
    heading.append(document.createTextNode(title));
    section.append(heading);
    container.append(section);
    return section;
  }

  // --- explorer -----------------------------------------------------------
  const searchForm = document.createElement("form");
  searchForm.dataset.action = "search";
  const searchLabel = document.createElement("label");
  searchLabel.append(document.createTextNode("חיפוש בפרויקט "));
  const searchInput = document.createElement("input");
  searchInput.name = "query";
  searchInput.dir = "auto";
  searchInput.setAttribute("aria-label", "חיפוש בפרויקט");
  searchLabel.append(searchInput);
  searchForm.append(searchLabel);
  const searchGo = button(document, "חיפוש", "search-go");
  searchGo.type = "submit";
  searchForm.append(searchGo);
  const hits = document.createElement("ul");
  hits.dataset.hits = "search";
  const tree = document.createElement("ul");
  tree.dataset.tree = "files";
  const up = button(document, "תיקייה למעלה", "up");
  up.hidden = true;
  explorer.append(searchForm, hits, up, tree);
  let treePath = "";

  function renderEntries(entries, dir) {
    tree.replaceChildren();
    treePath = dir;
    up.hidden = dir === "";
    if (!entries.length) {
      const empty = document.createElement("li");
      empty.append(document.createTextNode("אין קבצים להצגה."));
      tree.append(empty);
      return;
    }
    for (const entry of entries) {
      const item = document.createElement("li");
      const control = document.createElement("button");
      control.type = "button";
      const path = joinPath(dir, entry.name);
      control.dataset.path = path;
      control.dataset.kind = entry.dir ? "dir" : "file";
      control.append(isolate(document, entry.name));
      control.addEventListener("click", () => {
        if (entry.dir) loadTree(path).catch(report);
        else openFile(path).catch(report);
      });
      item.append(control);
      tree.append(item);
    }
  }

  async function loadTree(dir) {
    const ticket = ++treeTicket;
    const result = await call("workspace.files.tree", { path: dir });
    if (disposed || ticket !== treeTicket) return;
    renderEntries(result.entries ?? [], dir);
  }

  up.addEventListener("click", () => {
    const parent = treePath.includes("/") ? treePath.slice(0, treePath.lastIndexOf("/")) : "";
    loadTree(parent).catch(report);
  });

  searchForm.addEventListener("submit", (event) => {
    event.preventDefault();
    const query = searchInput.value.trim();
    if (!query) return;
    const ticket = ++searchTicket;
    call("workspace.search", { query }).then((result) => {
      if (disposed || ticket !== searchTicket) return;
      hits.replaceChildren();
      for (const hit of result.hits ?? []) {
        const item = document.createElement("li");
        const control = document.createElement("button");
        control.type = "button";
        control.dataset.hit = hit.path;
        control.append(isolate(document, `${hit.path}:${hit.line}`));
        control.addEventListener("click", () => openFile(hit.path).catch(report));
        item.append(control);
        hits.append(item);
      }
      if (!result.hits?.length) {
        const empty = document.createElement("li");
        empty.append(document.createTextNode("אין תוצאות."));
        hits.append(empty);
      }
    }).catch((error) => { if (!disposed && ticket === searchTicket) report(error); });
  });

  // --- editor -------------------------------------------------------------
  const editorPathLine = document.createElement("p");
  editorPathLine.dataset.editorPath = "true";
  const save = button(document, "שמירה", "save");
  save.disabled = true;
  const editorMount = document.createElement("div");
  editorMount.dataset.editorHost = "true";
  editorPane.append(editorPathLine, save, editorMount);
  editorPathLine.append(document.createTextNode("בחרו קובץ בסייר כדי לערוך."));

  save.addEventListener("click", () => {
    if (!editorHandle || !editorPath) return;
    const handle = editorHandle;
    const path = editorPath;
    container.dataset.fileState = "saving";
    // save() encodes the logical bytes and emits workspace.file.write. The
    // editor's send records that frame; writeFileBase64 performs it once,
    // including the PTY fallback when the daemon has no file method yet.
    const saved = handle.save();
    const contentBase64 = saved.command?.params?.content_base64
      ?? saved.command?.params?.payload?.content_base64;
    writeFileBase64(call, path, contentBase64).then(() => {
      if (disposed || handle !== editorHandle || path !== editorPath) return;
      handle.accepted(0, saved.bytes);
      container.dataset.fileState = "saved";
      setStatus("הקובץ נשמר.");
      return refreshGit();
    }).catch((error) => { if (!disposed && handle === editorHandle) report(error); });
  });

  async function openFile(path) {
    const ticket = ++openTicket;
    const bytes = await readFileBytes(call, path);
    if (disposed || ticket !== openTicket) return;
    editorHandle?.dispose();
    editorSurface?.dispose();
    editorMount.replaceChildren();
    editorSurface = mount(editorMount, {
      catalog,
      send(command) {
        if (command?.method === "workspace.file.write") return Promise.resolve({});
        const pending = request(command.method, command.params ?? {});
        pending.catch((error) => report(error));
        return pending;
      },
    });
    editorHandle = editorSurface.editor({
      path, bytes, engine, project_id: projectId, expected_rev: 0,
    });
    editorPath = path;
    save.disabled = false;
    editorPathLine.replaceChildren(isolate(document, path));
    container.dataset.openPath = path;
    container.dataset.fileState = "open";
  }

  // --- diff ---------------------------------------------------------------
  const gitList = document.createElement("ul");
  gitList.dataset.git = "status";
  const hunks = document.createElement("div");
  hunks.dataset.hunks = "git";
  const reviewMount = document.createElement("div");
  reviewMount.dataset.reviewHost = "true";
  diffPane.append(gitList, hunks, reviewMount);

  function renderGit(files) {
    gitList.replaceChildren();
    if (!files.length) {
      const empty = document.createElement("li");
      empty.append(document.createTextNode("אין שינויים להצגה."));
      gitList.append(empty);
      return;
    }
    for (const file of files) {
      const item = document.createElement("li");
      const control = document.createElement("button");
      control.type = "button";
      control.dataset.path = file.path;
      control.dataset.staged = file.staged ?? "";
      control.dataset.unstaged = file.unstaged ?? "";
      control.append(isolate(document, `${file.staged ?? ""}${file.unstaged ?? ""} ${file.path}`));
      control.addEventListener("click", () => showHunks(file.path).catch(report));
      item.append(control);
      gitList.append(item);
    }
  }

  async function refreshGit() {
    const result = await call("workspace.git.status", {});
    renderGit(result.files ?? []);
    return result;
  }

  async function showHunks(path) {
    const ticket = ++hunksTicket;
    const result = await call("workspace.git.hunks", { path });
    if (disposed || ticket !== hunksTicket) return;
    hunks.replaceChildren();
    const list = result.hunks ?? [];
    if (!list.length) {
      const empty = document.createElement("p");
      empty.append(document.createTextNode("אין מקטעים להצגה."));
      hunks.append(empty);
      return;
    }
    for (const hunk of list) {
      const block = document.createElement("article");
      block.dataset.hunk = String(hunk.index);
      const pre = document.createElement("pre");
      pre.dir = "ltr";
      pre.append(document.createTextNode(hunk.text ?? ""));
      const stage = button(document, "הכנסה לאינדקס", "stage");
      stage.dataset.path = path;
      stage.dataset.index = String(hunk.index);
      stage.addEventListener("click", () => {
        call("workspace.git.stage_hunk", { path, index: Number(hunk.index) }).then(async () => {
          container.dataset.gitState = "staged";
          setStatus("המקטע הוכנס לאינדקס.");
          await refreshGit();
          await showHunks(path);
        }).catch(report);
      });
      block.append(pre, stage);
      hunks.append(block);
    }
  }

  function showReview(event) {
    const review = event.payload?.review;
    if (!review?.hunks) return;
    reviewHandle?.dispose();
    reviewSurface?.dispose();
    reviewMount.replaceChildren();
    reviewSurface = mount(reviewMount, {
      catalog,
      send(command) {
        const pending = request(command.method, command.params ?? {});
        pending.catch((error) => report(error));
        return pending;
      },
    });
    reviewHandle = reviewSurface.review({
      review,
      project_id: projectId,
      expected_rev: event.rev ?? 0,
    });
  }

  // --- terminal -----------------------------------------------------------
  const terminalOutput = document.createElement("pre");
  terminalOutput.dataset.terminal = "output";
  terminalOutput.dir = "ltr";
  const terminalForm = document.createElement("form");
  terminalForm.dataset.action = "terminal-send";
  const terminalInput = document.createElement("input");
  terminalInput.dir = "ltr";
  terminalInput.setAttribute("aria-label", "קלט למסוף");
  terminalInput.disabled = true;
  const start = button(document, "מסוף חדש", "terminal-start");
  const sendLine = button(document, "שליחה", "terminal-send");
  sendLine.type = "submit";
  terminalForm.append(terminalInput, sendLine);
  terminalPane.append(start, terminalOutput, terminalForm);
  terminalOutput.append(document.createTextNode(""));

  async function pollTerminal(id) {
    if (disposed || !id || terminalId !== id) return;
    try {
      const chunk = await request("workspace.pty.read", { id, from: terminalFrom, limit: 48000 });
      if (disposed || terminalId !== id) return;
      if (chunk?.text) terminalOutput.append(document.createTextNode(chunk.text));
      const next = Number(chunk?.next ?? terminalFrom);
      const advanced = next > terminalFrom;
      terminalFrom = next;
      if (chunk?.exit !== null && chunk?.exit !== undefined) {
        if (advanced) {
          terminalTimer = setTimeout(() => pollTerminal(id), 0);
          return;
        }
        container.dataset.terminalState = "exited";
        return;
      }
    } catch (error) {
      if (disposed || terminalId !== id) return;
      if (error?.message === "not connected" || error?.message === "disconnected") {
        terminalTimer = setTimeout(() => pollTerminal(id), 200);
        return;
      }
      report(error);
      return;
    }
    terminalTimer = setTimeout(() => pollTerminal(id), 200);
  }

  start.addEventListener("click", () => {
    const ticket = ++terminalTicket;
    if (terminalTimer) { clearTimeout(terminalTimer); terminalTimer = null; }
    const previousId = terminalId;
    terminalId = null;
    if (previousId) call("workspace.pty.close", { id: previousId }).catch(() => {});
    call("workspace.pty.start", { argv: [], rows: 24, cols: 80 }).then((started) => {
      if (disposed || ticket !== terminalTicket) {
        if (started?.id) call("workspace.pty.close", { id: started.id }).catch(() => {});
        return;
      }
      terminalId = started.id;
      terminalFrom = 0;
      terminalInput.disabled = false;
      terminalOutput.replaceChildren();
      container.dataset.terminalId = terminalId;
      container.dataset.terminalState = "live";
      pollTerminal(terminalId);
    }).catch((error) => { if (!disposed && ticket === terminalTicket) report(error); });
  });

  terminalForm.addEventListener("submit", (event) => {
    event.preventDefault();
    if (!terminalId) return;
    const line = terminalInput.value.endsWith("\n") ? terminalInput.value : `${terminalInput.value}\n`;
    terminalInput.value = "";
    call("workspace.pty.write", { id: terminalId, data: line }).catch(report);
  });

  // --- activity and kanban ------------------------------------------------
  const activityList = document.createElement("ol");
  activityList.dataset.activity = "log";
  activityPane.append(activityList);
  const columns = new Map();
  const board = document.createElement("div");
  board.className = "kanban";
  for (const state of TASK_STATES) {
    const column = document.createElement("section");
    column.dataset.column = state;
    const title = document.createElement("h3");
    title.append(document.createTextNode(label(catalog, state, state)));
    const list = document.createElement("ol");
    column.append(title, list);
    columns.set(state, list);
    board.append(column);
  }
  kanbanPane.append(board);

  function renderActivity() {
    activityList.replaceChildren();
    const entries = activityEntries(events);
    if (!entries.length) {
      const empty = document.createElement("li");
      empty.append(document.createTextNode("אין פעילות להצגה."));
      activityList.append(empty);
      return;
    }
    for (const entry of entries) {
      const item = document.createElement("li");
      item.dataset.seq = String(entry.seq);
      item.dataset.entity = entry.entity;
      const kind = entry.kind?.split(".")[0];
      item.append(document.createTextNode(`${label(catalog, kind, "אירוע")} `));
      item.append(isolate(document, entry.entity));
      if (entry.title && entry.title !== entry.entity) {
        item.append(document.createTextNode(" "));
        item.append(isolate(document, entry.title, "auto"));
      }
      activityList.append(item);
    }
  }

  function renderKanban() {
    for (const list of columns.values()) list.replaceChildren();
    const cards = kanbanCards(entities);
    const placed = new Set();
    for (const card of cards) {
      const list = columns.get(card.state);
      const item = document.createElement("li");
      item.dataset.entity = card.id;
      item.dataset.state = card.state;
      item.append(isolate(document, card.title, "auto"));
      list.append(item);
      placed.add(card.state);
    }
    for (const [state, list] of columns) {
      if (placed.has(state)) continue;
      const empty = document.createElement("li");
      empty.dataset.empty = state;
      empty.append(document.createTextNode("אין פריטים."));
      list.append(empty);
    }
  }

  function applyEvent(event) {
    if (!event || !Number.isSafeInteger(event.seq) || seen.has(event.seq)) return;
    seen.add(event.seq);
    events.push(event);
    if (typeof event.entity === "string" && stateOf(event)) {
      const prev = entities.get(event.entity);
      const prevTitle = prev?.payload?.title ?? prev?.payload?.name;
      const hasTitle = Boolean(event.payload?.title || event.payload?.name);
      const stored = !hasTitle && prevTitle
        ? { ...event, payload: { ...(event.payload ?? {}), title: prevTitle } }
        : event;
      entities.set(event.entity, stored);
    }
    renderActivity();
    renderKanban();
    if (event.payload?.review) showReview(event);
  }

  renderActivity();
  renderKanban();

  async function begin() {
    if (!rootPath) {
      setStatus("חסר נתיב הפרויקט. פתחו את הלקוח מהכתובת שהשירות מציג.");
      container.dataset.ready = "no-root";
      return;
    }
    try {
      await call("workspace.open", { root: rootPath });
      await loadTree("");
      await refreshGit();
      container.dataset.ready = "workspace";
    } catch (error) {
      container.dataset.ready = "error";
      report(error);
    }
  }

  const starting = begin();

  return {
    applyEvent,
    starting,
    dispose() {
      disposed = true;
      if (terminalTimer) clearTimeout(terminalTimer);
      editorHandle?.dispose();
      editorSurface?.dispose();
      reviewHandle?.dispose();
      reviewSurface?.dispose();
    },
    // Exposed for the headless suite's assertions about pure view state.
    snapshot() {
      return {
        openPath: editorPath,
        activity: activityEntries(events),
        cards: kanbanCards(entities),
        terminalId,
      };
    },
    stateOf,
  };
}
