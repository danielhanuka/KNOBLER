# MCP dependencies

Uses only workspace crates (`knobler-policy`, `knobler-proto`, `knobler-store`,
`knoblerd`) and the workspace's already-pinned dev dependency `tempfile` (`=3.23.0`).
No new third-party crates are introduced. Third-party release tags, commits,
registry SHA-256 digests and upstream notices for `tempfile` and transitive
workspace dependencies are recorded in
[knobler-store/THIRD_PARTY.md](../knobler-store/THIRD_PARTY.md) and
[docs/THIRD_PARTY_NOTICES.md](../../docs/THIRD_PARTY_NOTICES.md).
