# KNOBLER product role contracts (ORC-06, D-06)

This directory defines the 16 **product** roles from `docs/ORGANIZATION.md`.
They are runtime role contracts, not the development-agent roles in
`tasks/agents.json`.

## Source files and generated registry input

The canonical, independently versioned source files are:

- `roles/<ID>.yaml` — schema `knobler-role/v1`: id, name, tier, purpose,
  inputs, outputs, capability-set reference, activation skill, required gates
  and contract-test binding.
- `capabilities/<ID>.yaml` — schema `knobler-capability-set/v1`: the bounded
  capability labels for that role. A label defines role scope; it does not
  grant tool execution, hook execution, network access, spend or a policy
  exception.

Each role contract and capability set has its own semantic version. After
editing either source, bump that source's version and run:

```bash
python3 harness/role_contracts.py generate
python3 harness/role_contracts.py check
mkdir -p harness/target/tmp
TMPDIR="$PWD/harness/target/tmp" python3 -m unittest discover -s harness/checks -v
```

The first command deterministically generates the open Agent Skills bundle in
`skills/<lowercase-id>/` and `tests/role-<lowercase-id>-contract.yaml`; their
registry version follows the role contract version. The second is a no-write
validation and drift check. The unit tests also prove independent
role/capability versioning, stale-output refusal and symlink-safe generation.
The drift check verifies the complete
D-06 inventory, purpose, tier and capabilities, all required contract fields,
versions, tokens, front matter, exact source copies and test bindings. Do not
hand-edit generated files.

Each skill bundle contains `SKILL.md`, `contract.yaml` and
`capabilities.yaml`. The latter two are exact copies of the canonical source.
Each T40 declarative test contains both complete source documents as its
assertions, in addition to `requires_name` and `requires_description`.
Consequently the T40 skill digest covers the role contract and capability set,
and changing either copy makes the test run again and fail until the generated
bundle is made consistent. The pre-dispatch build must run the `check` command
so stale generated input is rejected before the registry is opened.

## Role inventory

| Role | Tier | Activation skill | D-06 capabilities |
|---|---|---|---|
| MGR | deep | `mgr` | plan, dispatch, critique, routing |
| ARC | deep | `arc` | review, decide, document |
| COR | deep | `cor` | implement, verify, optimize |
| APL | build | `apl` | implement, test, ship |
| WEB | build | `web` | implement, test, ship |
| HEB | hebrew | `heb` | audit, measure, fix |
| SEC | deep | `sec` | design, verify, enforce |
| PRV | build | `prv` | wrap, test, fallback |
| ORC | deep | `orc` | schedule, monitor, propose |
| HAR | build | `har` | register, compile, gate |
| QA | build | `qa` | test, verify, measure |
| REL | build | `rel` | build, ship, audit |
| INT | build | `int` | isolate, grant, verify |
| LRN | build | `lrn` | evaluate, propose, promote |
| AUT | build | `aut` | spawn, confine, stop |
| RNT | deep | `rnt` | serve, index, watch |

Skill ids are lowercase because the T40 registry id grammar rejects uppercase;
the canonical D-06 role ids remain uppercase.

## Fail-closed T40 activation

T40 gates `Kind::Skill` and `Kind::Hook`; it does not gate `Kind::Agent` and
does not scan an arbitrary `roles/` directory. A product role therefore uses
its portable skill as its registry activation handle. This uses the merged T40
mechanism directly rather than adding a parallel activation decision.

For every dispatch, T40 reconciles each role skill against its declared test.
The resulting effective manifest is the dispatcher's activation decision:

- `Kind::Skill`, id `<lowercase-role>`, `active: true`: the role is eligible.
- `active: false`: activation is refused; the dispatcher must not select the
  role. `ReconcileReport.rejected` carries the failed-test reason.
- Missing tests, empty assertions, wrong subjects, failed assertions and stale
  content/test bindings are all failures under T40.

The receipt pins the effective manifest digest, including each role's content
digest and active flag. Imported instruction text is not an input to skill
activation.

Run the actual T40 integration probe from the repository root:

```bash
mkdir -p harness/target/tmp
CARGO_TARGET_DIR="$PWD/harness/target" \
TMPDIR="$PWD/harness/target/tmp" \
cargo test --manifest-path harness/probes/t40-registry/Cargo.toml -- \
  --test-threads=1 --nocapture
```

The probe first activates all 16 roles and checks all 16 test executions. It
then works on a temporary copy, changes each role's contract bytes without
changing its test, requires `active == false` and a `contains` rejection,
checks that the other 15 roles are unaffected, restores the bytes and requires
the original manifest digest to return.

## Adapter boundary

These are provider-neutral contracts and Agent Skills directories. Adapter
compilers may render them natively, but must report any required gate or other
constraint they cannot enforce **before dispatch**. A compiled file is never
a replacement for the canonical YAML or for T40's activation result.
