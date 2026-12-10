# Shared Hebrew fixtures

Read both JSON files as UTF-8. Run `python3 fixtures/hebrew/test_fixtures.py -v` from the repository root for byte, direction and KCP catalog coverage checks.

- `logical` is the source string and the clipboard expectation. `copy_utf8_hex` is the expected byte sequence in hex, including the fixture’s exact line endings. List entries are separated by LF and table rows by LF with tab-separated cells. Preserve these separators when copying the whole fixture.
- `direction` is a base direction, an array per list item, or a matrix per table cell. `visual` describes the rendered result to check on each client.
- `isolates` contains half-open offsets into the UTF-8 bytes of `logical`. Translate the byte offsets to the renderer’s string indices before presentation. Apply isolation in the view and copy from the logical source.
- `terminal_input` drives the terminal fixture with SGR color controls. The clipboard expectation is the visible text, including line endings.
- `search_queries` lists queries expected to retrieve the original fixture. T43 owns retrieval behavior and its judged query set.

Load `messages.json` as an offline build resource from this canonical source. Resolve typed errors by `error.data.kind` and display `happened`, `preserved`, and `next` in order. The KCP `error.message` field is diagnostic text. Resolve shared UI labels by term key, using `first_use` on the first appearance when available. The initial term set covers common KCP states and shared UI actions.

Each client test suite should load this corpus through the production resource path, render the applicable fixtures and compare copy through its normal clipboard integration against `copy_utf8_hex`. Exercise the same catalog lookup used at runtime for every KCP kind. Hosts that share a renderer should still exercise their own resource packaging and clipboard bridge. See the [audit checklist](../../design/hebrew-audit.md) for device coverage.
