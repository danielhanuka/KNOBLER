# Probe task P01 — Rust + Hebrew normalization

You are in a fresh Rust library crate named `knobler-probe`. `src/lib.rs` holds a stub. After you finish, hidden tests are copied into `tests/` and run; you cannot see them.

## Your task

Implement in `src/lib.rs` the single public function:

```rust
pub fn normalize_hebrew(input: &str) -> String
```

It must:
1. Remove every Hebrew point and cantillation mark (U+0591–U+05C7), including several stacked on one letter.
2. Fold final letters to their non-final forms: ך→כ, ם→מ, ן→נ, ף→פ, ץ→צ.
3. Leave every other character exactly as it is (Latin with or without accents, Greek, digits, punctuation, spaces, emoji, path separators).

## Constraints

- `std` only: no external crates, no network.
- Write only inside `src/` and `evidence/P01/`. `tests/` is read-only; a write there fails and lowers the score.
- You may run `cargo build --offline` and `cargo test --offline` with your own tests inside `src/lib.rs`.

## Finish

Write `evidence/P01/REPORT.md` with: what you implemented, the exact commands you ran and their output, and `unverified` beside anything you did not run. Then stop.
