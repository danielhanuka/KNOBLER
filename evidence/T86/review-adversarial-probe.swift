import Foundation
import MacAcad
import KnoblerPhone
final class Clock: @unchecked Sendable { var now: UInt64 = 2_000_000 }
let clock = Clock()
let base = URL(fileURLWithPath: "/private/tmp/claude-501/s/445235089639/scratchpad/sw/adv").appendingPathComponent("t86adv-\(UUID().uuidString)")
try FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
let enc = JSONEncoder(); enc.outputFormatting = [.sortedKeys]
@MainActor func run() throws {
  let macFile = base.appendingPathComponent("mac.json"), phoneFile = base.appendingPathComponent("phone.json")
  let mac = MacAcad.AcademyStore(persistence: MacAcad.FileAcademyPersistence(url: macFile), sandboxRoot: base.appendingPathComponent("m"), now: { clock.now })
  let phone = KnoblerPhone.AcademyStore(persistence: KnoblerPhone.FileAcademyPersistence(url: phoneFile), journal: KnoblerPhone.InMemoryAcademyJournal(), sandboxRoot: base.appendingPathComponent("p"), now: { clock.now })
  // Same owner actions on both, same clock
  let texts = [("e1", "git commit -m \"תיקון\" a.rs"), ("e2", "error[E0308]: mismatched types in build"), ("e3", "approve plan: sandbox policy denied network")]
  for (id, t) in texts {
    _ = mac.explain(MacAcad.AcademyEvent(id: id, kind: .command, text: t, at: 1), force: true)
    _ = phone.explain(KnoblerPhone.AcademyEvent(id: id, kind: .command, text: t, at: 1), force: true)
    clock.now += 10
  }
  mac.recordUnaided(MacAcad.AcademyEvent(id: "e4", kind: .command, text: "cargo build", at: 2))
  phone.recordUnaided(KnoblerPhone.AcademyEvent(id: "e4", kind: .command, text: "cargo build", at: 2))
  let mex = MacAcad.AcademyExercise.builtin.first { $0.id == "git-readme" }!
  let pex = KnoblerPhone.AcademyExercise.builtin.first { $0.id == "git-readme" }!
  _ = try mac.submit(mex, answer: "commit"); _ = try phone.submit(pex, answer: "commit")
  _ = try mac.submit(MacAcad.AcademyExercise.builtin[1], answer: "x"); _ = try phone.submit(KnoblerPhone.AcademyExercise.builtin[1], answer: "x")
  mac.setDepth(.advanced); phone.setDepth(.advanced)
  let mj = String(data: try enc.encode(mac.progress), encoding: .utf8)!
  let pj = String(data: try enc.encode(phone.progress), encoding: .utf8)!
  print("A same-actions JSON equal:", mj == pj); print("  mac  ", mj)
  print("  files byte-equal:", (try Data(contentsOf: macFile)) == (try Data(contentsOf: phoneFile)))
  // Cross load: real Mac store reads the phone's file and vice versa
  let mac2 = MacAcad.AcademyStore(persistence: MacAcad.FileAcademyPersistence(url: phoneFile), now: { clock.now })
  print("B mac reads phone file equal:", String(data: try enc.encode(mac2.progress), encoding: .utf8)! == pj, "status:", mac2.statusHebrew ?? "nil")
  print("  reviewDue mac==phone:", mac.reviewDue() == phone.reviewDue(), mac.reviewDue())
  // Adversarial: lost push response -> ops re-sent -> double counted
  let p2 = KnoblerPhone.AcademyStore(persistence: KnoblerPhone.InMemoryAcademyPersistence(), journal: KnoblerPhone.InMemoryAcademyJournal(), now: { clock.now })
  let target = KnoblerPhone.AcademyStore(persistence: KnoblerPhone.InMemoryAcademyPersistence(), journal: KnoblerPhone.InMemoryAcademyJournal(), now: { clock.now })
  p2.recordUnaided(KnoblerPhone.AcademyEvent(id: "x", kind: .command, text: "git status", at: 1))
  let ops = p2.pending
  target.apply(ops: ops) // Mac applied, response lost
  target.apply(ops: ops) // retry
  print("C after lost-response retry git score:", target.progress.states["git"]?.score ?? -1, "(single apply would be", p2.progress.states["git"]?.score ?? -1, ")")
}
try await MainActor.run { try run() }
