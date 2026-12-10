---
name: hebrew-check
description: Check a KNOBLER user-facing surface (Mac, iPhone, web, Surface Kit, error text) against the Hebrew fixture corpus and the audit checklist. Use when building or reviewing anything that renders, edits, copies, searches or speaks Hebrew.
---

# Hebrew check

Source of the rules: `docs/HEBREW_UX.md` (rules 1–11, corpus, checklist). Corpus: `fixtures/hebrew/` (created by T32; until it lands use the minimum set listed in `docs/HEBREW_UX.md`).

## Steps

1. List the surfaces your change touches (screen, pane, message type, error).
2. For each surface, load every corpus fixture that applies and record per fixture:
   - rendering matches the expected visual order description;
   - copy from the surface returns the expected bytes (`shasum -a 256` of the clipboard equals the fixture's);
   - no rendering aid (isolate, mark) was written into user content.
3. Caret and selection: move and select across a Hebrew/Latin boundary; movement is visual, selection is logical.
4. Blocks: code, diff and terminal are LTR and left-aligned even with Hebrew inside; chat paragraphs take direction from their first strong character; chrome stays RTL.
5. Inserted values (paths, identifiers, model names, numbers with units, URLs, commands) are isolated so punctuation does not jump sides.
6. Keyboard-only path with the Hebrew layout active; VoiceOver order; largest Dynamic Type; dark-mode contrast.
7. Every KCP error shown on the surface has Hebrew text stating what happened, what was preserved and what to do next.

## Evidence

One row per checklist item per surface in `evidence/<TASK>/REPORT.md` (or `REVIEW.md`): fixture ID, device and OS, pass or fail, screenshot or recording file name. An item that needs a physical device you do not have is `unverified (needs device)`, never pass.

## Defects

File each failure against the task that owns the surface, in your report under Requests. Never patch another agent's code.

<!-- GENERATED mirror of .agents/skills/hebrew-check/SKILL.md by `scripts/plan.py gen`. Edit the source. -->
