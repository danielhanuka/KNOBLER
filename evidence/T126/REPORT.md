# Report T126

BLOCKED: The supervised worktree denies Cargo and SwiftPM build writes and nested SwiftPM confinement. The lead must apply the Swift fixture patch below and run acceptance in a checkout with build access and normal host confinement.

Branch task-T126, base a9e2025cfebbc914cb1b6bfc93db2e5daa5c8281. Implementer: Codex (GPT-6). Environment: arm64 macOS 27.2.1 (26B131), rustc 1.100.1, Apple Swift 6.4.2. The installed LAN daemon and Ollama were running during verification attempts.

## Diagnosis

The RealDaemon fixture runs git init without creating a commit. Since T114 (2a39b3f), the daemon wires step execution for registered projects. The winning plan.approve first journals plan.approved, then calls dispatch_journaled. Runtime::prepare_repo runs git rev-parse HEAD to seed the integration branch. Without a commit, the Git error becomes ExecError::Io and the daemon returns outcome_unknown despite having recorded the approval. The losing command sees the bumped revision and receives stale_revision. T19's historical output shows one new approval event and no step events.

The test also sends a second plan approval after STOP without resuming. The stopped-project guard added by T119 (d0d7049) rejects it with policy_denied before another approval is recorded. These paths explain the reported replies from source. Live reproduction was blocked before the suite could start.

## Acceptance

Five consecutive passes with the installed daemon and Ollama active: **unverified**.

Command: `KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/ios --filter RealDaemon`.

Observed output (deciding lines, verbatim):

```text
error: You don’t have permission to save the file “repositories” in the folder “.build”.
sandbox-exec: sandbox_apply: Operation not permitted
```

The preliminary `cargo build -p knoblerd` was also denied:

```text
error: Operation not permitted (os error 1) at path "/Users/owner/Developer/KNOBLER-wt/T126/target72dGTF"
```

Daemon suite: **unverified**. `cargo test -p knoblerd` exited 101 before compilation:

```text
error: Operation not permitted (os error 1) at path "/Users/owner/Developer/KNOBLER-wt/T126/targetiApxNm"
```

### Concurrent daemon regression

Added `concurrent_local_and_phone_approvals_record_one_dispatch` to `crates/knoblerd/src/rpc.rs`. A barrier releases a local and a device RPC against the same plan revision. The test checks one accepted response, one stale revision at the winner's revision, an empty unknown-dispatch list, one persisted approval and one simulator dispatch receipt.

Command: `cargo test -p knoblerd concurrent_local_and_phone_approvals_record_one_dispatch`.

```text
error: Operation not permitted (os error 1) at path "/Users/owner/Developer/KNOBLER-wt/T126/targetN3odD2"
```

Result: test added, **execution unverified**. Rust formatting, diff whitespace, and `git apply --check` for the proposed Swift diff passed. The test creates a temporary Git fixture at runtime with no checked-in fixture to hash.

## Files

- `crates/knoblerd/src/rpc.rs` adds the daemon regression test.
- `evidence/T126/CHECKPOINT.md` records verification state.
- `evidence/T126/REPORT.md` records the diagnosis, checks and Swift patch.

## Requests

Apply this patch outside the T126 write paths. Rerun the five-pass acceptance sequence and Cargo suite from a checkout with regular build access and host confinement. The lead owns the scripts/ci.sh change. The worktree and nested sandbox denials were left in place.

```diff
--- a/apps/ios/Tests/KnoblerIOSTests/RealDaemonTests.swift
+++ b/apps/ios/Tests/KnoblerIOSTests/RealDaemonTests.swift
@@ -23,6 +23,19 @@
         git.arguments = ["init", "-q", repo.path]
         try git.run()
         git.waitUntilExit()
+        try #require(git.terminationStatus == 0)
+
+        let seed = Process()
+        seed.executableURL = URL(fileURLWithPath: "/usr/bin/git")
+        seed.currentDirectoryURL = repo
+        seed.arguments = [
+            "-c", "user.name=Knobler", "-c", "user.email=knobler@localhost",
+            "-c", "core.hooksPath=/dev/null", "commit", "--allow-empty",
+            "--no-gpg-sign", "-qm", "Seed test repository"
+        ]
+        try seed.run()
+        seed.waitUntilExit()
+        try #require(seed.terminationStatus == 0)
 
         let daemon = Process()
         daemon.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLERD_BIN"]!)
@@ -95,6 +108,11 @@
             return "accepted"
         })
         #expect(results.filter { if case .success = $0 { return true } else { return false } }.count == 1)
+        let refusals = results.compactMap { result -> String? in
+            if case .failure(let error) = result { return kind(error) }
+            return nil
+        }
+        #expect(refusals == ["stale_revision"])
         #expect(mac.state.history.filter { $0.kind == "plan.approved" }.count == 1)
         report("approved", mac, phone.controller)
         expectSame(mac, phone.controller)
@@ -114,6 +132,9 @@
         report("after phone STOP", mac, phone.controller)
         expectSame(mac, phone.controller)
         #expect(mac.state.activeRun?.state == .stopped)
+
+        try await mac.resume()
+        try await settle()
 
         // A second plan, approved by the phone alone.
         try await mac.sendMessage("אנא הצע תוכנית נוספת לאותו קובץ.")
```

## Open risks

Other post-record execution errors can still surface as approval RPC errors. The proposed fixture patch addresses the two reported failures. The broader approval acknowledgement guarantee remains unverified and is not implemented by the regression test.
