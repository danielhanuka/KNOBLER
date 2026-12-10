// Project KCP events onto stable entity ids. Replaying the same log updates the
// same ids; it does not mint a new task id.

const RUN_KIND = /^(?:run|task)\./;
const PLAN_KIND = /^plan\./;

export function createProjection(initial = {}) {
  const entities = new Map();
  let taskId = typeof initial.taskId === "string" ? initial.taskId : null;
  if (Array.isArray(initial.entities)) {
    for (const entity of initial.entities) {
      if (entity && typeof entity.id === "string") entities.set(entity.id, { ...entity });
    }
  }

  function apply(event) {
    if (!event || typeof event.entity !== "string" || !Number.isSafeInteger(event.seq)) return false;
    const previous = entities.get(event.entity);
    if (previous && event.seq <= previous.seq) return false;
    entities.set(event.entity, {
      id: event.entity,
      rev: event.rev,
      seq: event.seq,
      kind: event.kind,
      payload: event.payload ?? {},
    });
    if (typeof event.kind === "string" && RUN_KIND.test(event.kind)) taskId = event.entity;
    else if (taskId === null && typeof event.kind === "string" && PLAN_KIND.test(event.kind)) taskId = event.entity;
    return true;
  }

  function blocks() {
    const blocks = [];
    for (const entity of entities.values()) {
      const payload = entity.payload ?? {};
      if (typeof payload.text === "string" && payload.text) {
        blocks.push({ surface: "markdown", logical: payload.text });
      }
      if (typeof payload.diff === "string" && payload.diff) {
        blocks.push({ surface: "diff", logical: payload.diff });
      }
    }
    return blocks;
  }

  return {
    apply,
    blocks,
    snapshot() { return { taskId, entities: [...entities.values()] }; },
    /** Latest plan entity's revision, the number the Mac app shows on its proposal card. */
    planRevision() {
      let found = null;
      for (const e of entities.values()) {
        if (typeof e.kind === "string" && PLAN_KIND.test(e.kind) && (!found || e.seq > found.seq)) found = e;
      }
      return found ? { id: found.id, rev: found.rev } : null;
    },
    entity(id) { return entities.get(id) ?? null; },
    get taskId() { return taskId; },
    get size() { return entities.size; },
  };
}
