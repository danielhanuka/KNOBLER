# Recovery runbook

Runbook skeleton for KNOBLER 3.0. T12 and T46 own backup, restore and migration checks. T24 publishes the entry points for the first daily-use build.

## Interrupted run

1. Reconnect to the daemon and read the run’s last confirmed state. Record the build, run ID, last event sequence, and worktree.
2. Preserve the data root and worktree. If an external effect has an uncertain outcome, reconcile it using authoritative evidence before retrying.
3. If work must stop, use the run’s stop control and check the resulting state and preserved artifacts. Record any outstanding effects.

## Backup and restore

1. Use the supported online export for the installed build. Record its format version, revision and checksum. Confirm the export lists pairing requirements and excludes credential material.
2. Restore into an empty data root. Keep the existing root available until the restored copy passes validation.
3. Check record counts, attachment hashes, readable Hebrew history and evidence, plus registry digest and memory results where the export format covers them.
4. Reject corrupt exports. After a failed format migration, validate the prior version against the preserved root. Switch roots only after validation. Re-pair the devices and providers listed by the export.

Record device, OS, build, source and restored identifiers, checksums, observed results and reviewer in the [verification report](VERIFICATION_REPORT.md) or linked task evidence. Recovery steps are unverified until the owning task records a replay.
