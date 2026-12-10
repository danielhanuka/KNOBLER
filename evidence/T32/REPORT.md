BLOCKED — Mac, web and iPhone runtime catalog loading and package tests require changes outside T32 paths. The lead must assign the integration to T17, T18, T19 and T33 or authorize the corresponding paths. T20 needs working builds, a physical iPhone and the audit sessions to collect device evidence.

# Report T32

Branch `task-T32`, base `9981ebeaf96e69103ad8b25c0482df4dd5fa5a9c`. Implementer Codex (GPT-6). Local validation used arm64 macOS 27.2.1 (26B131), Python 3.12.16 and the system Swift/Core Text toolchain.

## Acceptance

### Corpus has machine-checkable expectations and is consumed by at least one test in each client package

Command

```sh
python3 fixtures/hebrew/test_fixtures.py -v
```

Output

```
test_catalog_covers_kcp (__main__.HebrewFixturesTest.test_catalog_covers_kcp) ... ok
test_catalog_messages (__main__.HebrewFixturesTest.test_catalog_messages) ... ok
test_corpus (__main__.HebrewFixturesTest.test_corpus) ... ok

----------------------------------------------------------------------
Ran 3 tests in 0.001s

OK
```

Machine-checkable corpus passed. Client package consumption and production resource loading are unverified on Mac, web and iPhone. Implementing those requires the package owners.

### A test fails when a KCP error has no catalog entry

Command

```sh
PYTHONDONTWRITEBYTECODE=1 python3 - <<'PY'
import importlib.util
import unittest

spec = importlib.util.spec_from_file_location("hebrew_fixtures", "fixtures/hebrew/test_fixtures.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
original = module.read_json

def with_new_error(path):
    value = original(path)
    if path == module.SCHEMA:
        value["$defs"]["ErrorKind"]["enum"].append("t32_uncataloged_probe")
    return value

module.read_json = with_new_error
suite = unittest.TestSuite([module.HebrewFixturesTest("test_catalog_covers_kcp")])
result = unittest.TextTestRunner(verbosity=2).run(suite)
assert len(result.failures) == 1 and "t32_uncataloged_probe" in result.failures[0][1]
print("Mutation rejected: t32_uncataloged_probe has no catalog entry.")
PY
```

Deciding output

```
AssertionError: Items in the second set but not the first:
't32_uncataloged_probe'

----------------------------------------------------------------------
Ran 1 test in 0.001s

FAILED (failures=1)
Mutation rejected: t32_uncataloged_probe has no catalog entry.
```

Result passed. The probe used an in-memory alteration to the enum.

### HEB-02 shared rendering and clipboard round-trip

Run the Chrome and direction, Inserted values and Clipboard rows in `design/hebrew-audit.md` on all three clients. Result unverified. No client render or clipboard output was collected. The Python test checks source data and expectations offline.

### HEB-03 accessibility audit per client with device evidence

Run the complete checklist in `design/hebrew-audit.md` and attach device evidence to each row. Result unverified. No client audit output was collected.

### Typography baseline

A Core Text probe called `CTFontGetGlyphsForCharacters` for ArialHebrew, Menlo-Regular and CourierNewPSMT with the UTF-16 sample `שָׁלוֹם בְּרֵאשִׁ֖ית ךםןףץ ABC 012`. The deciding lines were:

```
ArialHebrew false [65, 66, 67]
CourierNewPSMT true []
```

The missing glyphs in Arial Hebrew were Latin. Arial Hebrew and Courier New are the local typography baseline. Device fallback, shaping and line height are unverified.

## Fixture hashes

```
d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json
dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c  fixtures/hebrew/messages.json
```

## Files

- `fixtures/hebrew/corpus.json` contains 22 fixtures with logical UTF-8, base directions and visual expectations.
- `fixtures/hebrew/messages.json` contains all nine frozen KCP error kinds and initial shared labels.
- `fixtures/hebrew/test_fixtures.py` checks bytes, UTF-8 ranges, base directions and catalog coverage.
- `fixtures/hebrew/README.md` describes fixture and catalog consumption.
- `design/hebrew-audit.md` defines the device checklist, typography baseline and evidence format.
- `evidence/T32/CHECKPOINT.md` records progress and handoff.
- `evidence/T32/REPORT.md` records verification and unresolved acceptance.

## Requests

- T17 and T19 need to bundle the canonical catalog and exercise each Apple host’s production resource path and clipboard integration in package tests. Both XcodeGen specifications currently declare application targets without test targets.
- T18 needs to load the catalog offline and consume the corpus from its app test suite. T33 owns shared web renderer fixture tests and the host clipboard bridge.
- T20 needs to execute the audit on product builds. T43 owns retrieval behavior and T53 owns terminal behavior. File failures against the surface owner after reproduction.

## Open risks and next action

Review the shared term inventory against the shipped screens during client integration. Capture device fallback metrics and byte comparisons during T20 before marking HEB-02 or HEB-03 verified.
