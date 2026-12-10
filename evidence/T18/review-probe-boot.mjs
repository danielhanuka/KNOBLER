const notice = { hidden: true, textContent: "" };
const root = {};
globalThis.location = { search: "", origin: "http://127.0.0.1:47833" };
globalThis.document = { querySelector: (q) => (q === "#workspace" ? root : q === "#notice" ? notice : null) };
try { await import("../../web/app/src/boot.js"); console.log("imported, notice:", JSON.stringify(notice)); }
catch (e) { console.log("boot.js uncaught:", e.message, "| notice:", JSON.stringify(notice)); }
process.exit(0);
