# Recordings

Replay fixtures for the adapter contract suite (ORC-13). Header field `origin`:

- `recorded`: one real session, passed through the redactor (`knobler-providers record`).
- `synthetic`: a shape-only fixture written from the vendor's documented event format. It exercises
  the classifier and the suite but is **not** a recording and never counts as live proof.

`codex.*.synthetic.jsonl` exist because the sandbox cannot reach the owner's Codex login
(`Operation not permitted` reading `~/.codex/config.toml`). Replace them by running, outside the sandbox:
`knobler-providers record adapters/codex.json adapters/recordings/codex.jsonl gpt-5 "reply with the single word ok"`
and then `knobler-providers live adapters/codex.json gpt-5 "reply with the single word ok"`.

There is no `fm` fixture here. The Foundation Models CLI is not on the kit until a real session
passes live and from a recording made after `sudo fm license`. The captured refusal (exit 69)
lives at `crates/knobler-providers/tests/fixtures/fm-unlicensed.jsonl` and fails the suite.
