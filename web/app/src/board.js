// Activity and Kanban are two views of one event stream (MAC-06, WEB-03).
// A card is the latest event for an entity that names a task state.

export const TASK_STATES = Object.freeze([
  "proposed", "approved", "running", "verifying",
  "done", "failed", "stopped", "outcome_unknown",
]);

const STATE_SET = new Set(TASK_STATES);

export function stateOf(event) {
  const payload = event?.payload ?? {};
  if (typeof payload.state === "string" && STATE_SET.has(payload.state)) return payload.state;
  const kind = typeof event?.kind === "string" ? event.kind : "";
  if (kind === "plan.proposed" || kind === "plan.revised") return "proposed";
  if (kind === "plan.approved") return "approved";
  if (kind === "run.started" || kind === "run.resumed" || kind === "run.forked") return "running";
  if (kind === "run.stopped") return "stopped";
  if (kind === "step.reviewed") return "verifying";
  if (kind === "step.completed" || kind.endsWith(".done")) return "done";
  if (kind.endsWith(".failed")) return "failed";
  return null;
}

export function cardTitle(event) {
  const payload = event?.payload ?? {};
  if (typeof payload.title === "string" && payload.title) return payload.title;
  if (typeof payload.name === "string" && payload.name) return payload.name;
  return event?.entity ?? "";
}

// Newest first. `events` is the applied log, already de-duplicated by seq.
export function activityEntries(events) {
  return events.map((event) => ({
    seq: event.seq,
    entity: event.entity,
    kind: event.kind,
    state: stateOf(event),
    title: cardTitle(event),
  })).reverse();
}

// One card per entity, placed by the latest event that has a task state.
export function kanbanCards(entities) {
  const cards = [];
  for (const event of entities.values()) {
    const state = stateOf(event);
    if (!state) continue;
    cards.push({
      id: event.entity,
      state,
      seq: event.seq,
      title: cardTitle(event),
    });
  }
  cards.sort((a, b) => a.seq - b.seq || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  return cards;
}
