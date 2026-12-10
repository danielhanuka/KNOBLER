# Hebrew-first UX specification

Hebrew is the product's primary language; English appears inside it constantly as model names, identifiers, paths and code. The rules below are requirements HEB-01…HEB-04 in buildable form. The fixture corpus (T32) makes them testable; the audits (T20 and every phase gate) prove them on devices.

## Rules

1. **Layout** follows the interface language: leading/trailing constraints only, mirrored navigation and icons that imply direction; media controls, code and terminal panes are not mirrored.
2. **Direction per block, not per screen.** Each chat message, paragraph, list item and table cell gets its base direction from its first strong character. Interface chrome stays RTL regardless of content.
3. **Isolate every inserted value.** File paths, identifiers, model names, numbers with units, URLs and commands inserted into Hebrew text are wrapped in directional isolates (or the platform equivalent), so punctuation and slashes never jump sides.
4. **Code, diffs and terminal are always LTR blocks**, left-aligned, even when they contain Hebrew strings or comments. Hebrew inside them is rendered in logical order by the text engine; nothing is reordered in storage.
5. **Bytes are sacred.** Clipboard, search, Git paths and files keep the exact logical byte sequence. Rendering aids (isolates, marks) are never written into user content. Copy from any surface must round-trip.
6. **Search and memory** index a normalized form beside the original: niqqud and cantillation removed, final letters folded, Unicode normalized. One-letter prefixes (ו, ה, ב, כ, ל, מ, ש) are handled by the retrieval method chosen from the judged query set in T43. Displayed results always show the original text.
7. **Typography.** A Hebrew face and a monospace face with Hebrew coverage are chosen in T32 with license evidence; fallback is tested so a missing glyph never changes line height. Numbers are Western digits.
8. **Input.** Cursor movement is visual, selection is logical, and both are tested across a direction boundary. Keyboard shortcuts work with the Hebrew layout active. Composition and dictation insert at the logical position.
9. **Voice.** Hebrew dictation with embedded English terms is measured on recorded fixtures before an engine is chosen (T71). The transcript is shown for confirmation before it becomes a command.
10. **Wording.** Interface Hebrew is plain, direct and gender-neutral where the language allows; technical terms keep the English word on first use beside the Hebrew. Error messages state what happened, what was preserved and what to do next.
11. **Accessibility.** VoiceOver reads mixed text in the right order and language; every action is reachable by keyboard; contrast, Dynamic Type and light/dark modes are verified per client.

## Fixture corpus (T32, `fixtures/hebrew/`)

Each fixture has an ID, the logical string, the expected visual order description, and the expected bytes after copy. Minimum set: plain Hebrew; niqqud (שָׁלוֹם); final letters; prefixed words; Hebrew with an inline path, URL, version number, model name and shell command; sentence starting with English; nested quotes and brackets; bulleted and numbered lists; a table; a code block with Hebrew comment and string; a unified diff with Hebrew lines; terminal output mixing Hebrew file names and ANSI color; a long unbroken identifier; emoji; a date and a currency amount.

## Audit checklist (per client, per new surface)

Rendering of every fixture · caret and selection across boundaries · copy/paste byte check · search hit for niqqud and prefix variants · keyboard-only path · VoiceOver order · Dynamic Type at largest size · dark mode contrast · Hebrew error text present for every KCP error. Evidence is a device screenshot or recording per item, stored under the task's evidence directory.

## Known hard areas to measure early

Terminal emulators generally do not implement the bidirectional algorithm; T53 compares candidates on the corpus and records the behavior honestly. Editor components differ in RTL cursor and selection quality; the T34 spike decides by measurement and T51 integrates the choice. WebKit accessibility inside a native shell is measured in T34 and rechecked in T33.
