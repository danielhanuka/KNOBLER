import test from "node:test";
import assert from "node:assert/strict";
import { openProject, checkPath, createProjection, viewBlocks, createKcpClient } from "./src/index.js";

const err = (kind) => Object.assign(new Error(kind), { data: { kind } });
const project = { rev: 1, kind: "project.created", payload: { root: "/tmp/demo-repo" } };

test("a non-repository path gets a Hebrew error and nothing is opened", async () => {
  const calls = [];
  const request = async (m, p) => { calls.push(m); throw err("invalid"); };
  const r = await openProject({ request, projectId: "demo", root: "/tmp/not-a-repo" });
  assert.equal(r.ok, false);
  assert.match(r.error.text, /אינו מאגר Git/u);
  assert.deepEqual(calls, ["project.create"]);
});

test("empty and relative paths are refused locally in Hebrew", () => {
  assert.match(checkPath("  ").text, /נתיב/u);
  assert.match(checkPath("repo").text, /מלא/u);
  assert.equal(checkPath("/tmp/x"), null);
});

test("a project already opened from the Mac app is read, with the same id and revision", async () => {
  const calls = [];
  const request = async (m, p) => {
    calls.push([m, p.project_id]);
    if (m === "project.create") throw err("stale_revision");
    return { project };
  };
  const r = await openProject({ request, projectId: "demo", root: "/tmp/demo-repo" });
  assert.equal(r.ok, true);
  assert.equal(r.projectId, "demo");
  assert.equal(r.rev, 1);
  assert.deepEqual(calls, [["project.create", "demo"], ["project.get", "demo"]]);
});

test("other daemon failures are reported as unavailable, not as a bad path", async () => {
  const r = await openProject({ request: async () => { throw err("policy_denied"); }, projectId: "demo", root: "/tmp/x" });
  assert.match(r.error.text, /לא ניתן היה לפתוח/u);
});

test("the plan revision is shown beside the task", () => {
  const p = createProjection();
  p.apply({ seq: 3, entity: "plan-1", rev: 2, kind: "plan.proposed", payload: {} });
  assert.deepEqual(p.planRevision(), { id: "plan-1", rev: 2 });
  assert.ok(viewBlocks(p).some((b) => b.logical === "גרסת תוכנית: 2"));
});

test("only project.* commands may name another project", async () => {
  const sent = [];
  class S extends EventTarget {
    constructor() { super(); this.readyState = 1; queueMicrotask(() => this.dispatchEvent(new Event("open"))); }
    send(d) { sent.push(JSON.parse(d)); }
    close() {}
  }
  const c = createKcpClient({ endpoint: "ws://127.0.0.1:1/kcp", token: "t", projectId: "demo", WebSocketImpl: S, pageOrigin: "http://127.0.0.1:1" });
  c.connect();
  await new Promise((r) => setTimeout(r, 5));
  c.request("project.get", { project_id: "other" }).catch(() => {});
  c.request("conversation.send", { project_id: "other" }).catch(() => {});
  assert.equal(sent.at(-2).params.project_id, "other");
  assert.equal(sent.at(-1).params.project_id, "demo");
  c.close();
});
