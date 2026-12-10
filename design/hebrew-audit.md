# Hebrew client audit

Use the shared [fixture corpus](../fixtures/hebrew/corpus.json) and [message catalog](../fixtures/hebrew/messages.json). Run this checklist against the Mac app, iPhone app on a physical device, and web app in each supported browser. Apply it to every relevant surface. Record a reason when a surface does not expose the feature being audited.

| Check | Procedure and pass condition |
| --- | --- |
| Chrome and direction | Open navigation, dialogs and every fixture surface with the Hebrew interface active. Chrome follows RTL. Directional navigation mirrors; media controls and code panes retain their orientation. Chat follows the first strong character, including per list item and table cell. Code, diff and terminal remain left-aligned LTR. Match each fixture’s visual description across clients. |
| Inserted values | Render the marked ranges in the same paragraph as adjacent punctuation. Verify that slash order, parentheses, units and sentence punctuation match the fixture. |
| Clipboard | Copy the whole fixture and compare the platform clipboard’s UTF-8 against `copy_utf8_hex`. Paste into an editable input and repeat the comparison. Include trailing linefeeds, tabs, niqqud and emoji joiners. Copy a selection across a Hebrew/Latin boundary and compare against the corresponding logical substring. |
| Caret, selection and input | With the Hebrew keyboard active, traverse and extend selection across the path, nested quotes and code-string boundaries. Record visual caret movement and logical selection. Insert Hebrew composition and a confirmed mixed-language dictation transcript beside Latin text and verify logical insertion position. |
| Search | Index the originals and run each fixture’s `search_queries`. Record the matching fixture ID and confirm the result displays the original bytes. Record any prefix-retrieval failure against T43. |
| Keyboard | With the Hebrew keyboard layout active, reach and activate every action by keyboard, including Back, approval, STOP and dismissal. Record focus order, focus visibility and return focus. Pair a hardware keyboard with iPhone. |
| VoiceOver | Traverse controls, list and table positions, then read chat, code and diff. Record spoken order and Hebrew/English language switching with the speech output audible. Verify accessible names and status announcements during approval and errors. |
| Text scaling | On iPhone select the largest accessibility Dynamic Type size. On Mac use the largest supported text setting and on web exercise browser zoom. Verify wrapping, access to all actions, and no clipped glyphs or overlapping controls, including the longest identifier and a complete error. |
| Appearance and contrast | Repeat in light and dark appearance. Record measured foreground/background ratios for text, focus controls and diff highlights against the client’s accessibility targets. Verify status information remains distinguishable when color is unavailable. |
| Fonts | Measure baseline and line height for Latin-only lines, niqqud, cantillation and emoji fallback at the same size and style. Check default and largest supported text sizes for clipping or line-height shifts. |
| Errors | Inject each KCP error kind through the mock or an equivalent typed response. Verify all three catalog fields are visible and spoken in order. For an unknown outcome, verify that the UI directs the user to inspect state before another attempt. |

Use one evidence row per client, surface and applicable check. Record the actual build, device and OS, browser where applicable, fixture or error ID, action, expected and observed result, and a screenshot or recording filename. Store captures beside the task report. Include the copied-byte comparison for clipboard checks. Mark steps that require an unavailable device or surface as `unverified`. File failures under Requests against the owning task and rerun the affected rows after the fix.

| Client and build | Device, OS and browser | Surface | Check and fixture ID | Observed result | Pass, fail or unverified | Evidence file | Owning task |
| --- | --- | --- | --- | --- | --- | --- | --- |

## Typography baseline

Use locally available Arial Hebrew for Hebrew interface text and Courier New for monospace blocks. On the T32 Mac, Core Text confirmed direct coverage of fixture Hebrew letters, final forms, vowels and cantillation in both faces. Arial Hebrew uses a fallback for Latin letters. Verify glyph shaping and line metrics with each client’s actual layout engine. Use platform fallback where a face is unavailable and audit that fallback on the device.

These are host-provided fonts. The project ships no font binaries and relies on the host’s font license for local use. [Apple’s macOS font inventory](https://support.apple.com/en-euro/127491) · [Apple software license agreements](https://www.apple.com/legal/sla/)
