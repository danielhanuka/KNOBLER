# Recovery runbook

Recovery runbook for KNOBLER 3.0. Backup and restore are implemented on the installed build (T129); T12 and T46 own the underlying export, restore and migration checks. T24 publishes the entry points for the first daily-use build.

## Interrupted run

1. Reconnect to the daemon and read the run’s last confirmed state. Record the build, run ID, last event sequence, and worktree.
2. Preserve the data root and worktree. If an external effect has an uncertain outcome, reconcile it using authoritative evidence before retrying.
3. If work must stop, use the run’s stop control and check the resulting state and preserved artifacts. Record any outstanding effects.

## Backup and restore

The installed build has two commands (T129). Both print Hebrew results; neither copies a credential.

1. Back up while the service runs: `kn export create --out DIR`. The daemon writes `DIR/journal.sqlite3`, `DIR/attachments/` and `DIR/manifest.txt` (format `KNOBLER export v1`, event count, journal head, SHA-256 of the journal, `credentials 0` and the `re-pair` list: provider sign-ins, device keys and each paired device). `DIR` must not exist yet.
2. Restore offline into a new or empty data root: `kn export restore --from DIR --root NEWROOT`. The export is verified before anything is published; a corrupt or altered export and a non-empty root are refused and nothing changes. The restored root is private (directories 0700, files 0600).
3. Check the restored copy before switching: `knoblerd --root NEWROOT --port <free port>` in a terminal, then `kn --root NEWROOT doctor` (journal hash chain) and `kn --root NEWROOT events --project ID` against the same command on the old root (same count and content). Stop that daemon.
4. Switch only after the check: point the service at the new root (`kn --root NEWROOT service install`), keep the old root until the new one has been used, and re-pair the devices and providers listed in the manifest.

Lead replay on the owner's data, 12 Dec 2026 (phase2-rc7 with the restore-permission fix `5bd35ae`): 645 project events restored byte-identical, doctor clean, a tampered export and a non-empty root refused.

Record device, OS, build, source and restored identifiers, checksums, observed results and reviewer in the [verification report](VERIFICATION_REPORT.md) or linked task evidence. Recovery steps are unverified until the owning task records a replay.
