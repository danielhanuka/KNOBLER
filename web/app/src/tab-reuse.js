// One named workspace per browser profile (WEB-02). BroadcastChannel is per
// profile and per origin. Browsers without it, and tabs the browser will not
// close, are reported; they are not treated as a second successful claim.

export const TAB_REUSE_UNSUPPORTED =
  "הדפדפן הזה לא יכול לשתף כרטיסייה אחת בין חלונות. פתיחה נוספת יוצרת סביבת עבודה נוספת.";

export const TAB_REUSE_CLOSE_LIMIT =
  "סביבת העבודה כבר פתוחה בכרטיסייה אחרת. אפשר לעבור אליה ולסגור את הכרטיסייה הזו.";

function instanceId() {
  return globalThis.crypto?.randomUUID?.() ?? `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

export async function claimWorkspace({
  workspace = "default",
  Channel = globalThis.BroadcastChannel,
  onFocusRequest = () => {},
  timeoutMs = 300,
  handoff,
  onHandoff = () => {},
} = {}) {
  if (typeof Channel !== "function") {
    return { reused: false, owner: null, limitation: TAB_REUSE_UNSUPPORTED, release() {} };
  }
  const name = `knobler-workspace:${workspace}`;
  const id = instanceId();
  const channel = new Channel(name);
  const peers = new Set();
  // A later open carries a newer session (token, project). Give it to the owner;
  // BroadcastChannel stays inside this origin and browser profile.
  const early = [];
  const yieldTo = (owner) => {
    if (handoff) channel.postMessage({ type: "handoff", id, to: owner, session: handoff });
    channel.close();
    return { reused: true, owner, release() {} };
  };

  let timer;
  const answer = await new Promise((resolve) => {
    const finish = (value) => { clearTimeout(timer); resolve(value); };
    channel.onmessage = (event) => {
      const data = event.data;
      if (!data || typeof data !== "object" || data.id === id) return;
      if (data.type === "alive" && typeof data.id === "string") {
        finish(data);
        return;
      }
      if (data.type === "handoff") early.push(data);
      // A concurrent opener is announcing itself. Answer once so it hears us
      // even if our first hello was sent before its channel existed.
      if (data.type === "hello" && typeof data.id === "string" && !peers.has(data.id)) {
        peers.add(data.id);
        channel.postMessage({ type: "hello", id });
      }
    };
    channel.postMessage({ type: "hello", id });
    timer = setTimeout(() => resolve(null), timeoutMs);
  });

  if (answer?.id) return yieldTo(answer.id);

  let winner = id;
  for (const peer of peers) if (peer < winner) winner = peer;
  if (winner !== id) return yieldTo(winner);

  const accept = (data) => {
    if (data.to === id && data.session) onHandoff(data.session);
  };
  channel.onmessage = (event) => {
    const data = event.data;
    if (!data || data.id === id) return;
    if (data.type === "handoff") return accept(data);
    if (data.type !== "hello") return;
    onFocusRequest();
    channel.postMessage({ type: "alive", id });
  };
  channel.postMessage({ type: "alive", id });
  early.forEach(accept);
  return { reused: false, owner: id, release() { channel.close(); } };
}

/** A second open focuses the running instance. `start` runs only for the owner. */
export async function startWorkspace(start, opts = {}) {
  const claim = await claimWorkspace({
    ...opts,
    onFocusRequest: opts.onFocusRequest ?? (() => globalThis.focus?.()),
  });
  if (claim.reused) {
    try { globalThis.close?.(); } catch { /* the browser refused to close this tab */ }
    return { reused: true, limitation: TAB_REUSE_CLOSE_LIMIT };
  }
  return {
    reused: false,
    client: await start(),
    release: claim.release,
    limitation: claim.limitation ?? null,
  };
}
