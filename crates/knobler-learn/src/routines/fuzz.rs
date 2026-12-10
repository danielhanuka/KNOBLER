//! Black-box argument fuzzing, and the seeded app it is tested against.
//!
//! The fuzzer knows nothing about the program. It passes one argument per run,
//! taken first from the caller's corpus and then from a deterministic list of
//! boundary values and seeded random strings. It finds only crashes that one
//! argument can trigger.

use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use crate::compound::contains_bidi_control;

use super::exec::{ExecResult, RunLimits, run_program};
use super::gittool;
use super::types::{RoutineError, SeededApp};

pub const CRASH_SIGNATURE: &str = "panic: session buffer overflow";
pub const APP_PROGRAM: &str = "app/main.sh";
pub const APP_TEST_PROGRAM: &str = "app/test.sh";
pub const TEST_PROGRAM: &str = "app/failing_test.sh";
pub const CI_PROGRAM: &str = "app/ci.sh";
pub const TEST_SIGNATURE: &str = "assertion failed: session";
pub const CI_SIGNATURE: &str = "ci failed: job test";
/// Longest argument the seeded app accepts without crashing.
pub const SEEDED_LIMIT: usize = 128;

const SEEDED_MAIN: &str = r#"#!/bin/sh
input="${1-}"
if [ "${#input}" -gt 128 ]; then
  echo "panic: session buffer overflow" >&2
  exit 139
fi
echo "session $input"
"#;

const SEEDED_TEST: &str = r#"#!/bin/sh
[ "$(sh app/main.sh hello)" = "session hello" ] || exit 1
[ "$(sh app/main.sh)" = "session " ] || exit 1
"#;

const FAILING_TEST: &str = "\
#!/bin/sh
echo \"assertion failed: session\" >&2
exit 1
";

const CI_SCRIPT: &str = "\
#!/bin/sh
echo \"ci failed: job test\" >&2
exit 1
";

/// `rounds` distinct arguments.
///
/// Order is the caller's corpus, then over-long length probes, then short
/// boundary values, then seeded random strings. Length probes are not rotated.
/// From two rounds up, one input is longer than [`SEEDED_LIMIT`] even when the
/// corpus would otherwise fill the budget. A single round stays the caller's
/// input. The seed only rotates the short values and drives the random tail.
pub fn candidates(corpus: &[String], seed: u64, rounds: u32) -> Vec<String> {
    let mut head: Vec<String> = corpus.to_vec();
    // 256 is first so the first generated probe is already past SEEDED_LIMIT.
    head.extend([256, 1024, 4096, 64].map(|length| "A".repeat(length)));

    let mut short: Vec<String> = [
        "",
        " ",
        "0",
        "-1",
        "9223372036854775808",
        "--help",
        "%s%n%x",
        "../../..",
        "'\"`$()",
        "שלום",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let shift = (seed % short.len() as u64) as usize;
    short.rotate_left(shift);

    let wanted = rounds as usize;
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut state = seed | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut queue = head.into_iter().chain(short);
    let mut attempts = 0u32;
    while out.len() < wanted && attempts < 10_000 {
        attempts += 1;
        let input = queue.next().unwrap_or_else(|| {
            let roll = next();
            let length = if roll % 4 == 0 {
                129 + (next() % 512)
            } else {
                1 + (next() % 24)
            };
            (0..length)
                .map(|_| char::from(b'!' + (next() % 94) as u8))
                .collect()
        });
        if seen.insert(input.clone()) {
            out.push(input);
        }
    }
    // The corpus is tried first. It must not be able to spend every round on
    // a short input and hide a length crash.
    if wanted >= 2 && !out.iter().any(|input| input.len() > SEEDED_LIMIT) {
        if let Some(slot) = out.last_mut() {
            *slot = "A".repeat(256);
        }
    }
    out
}

/// Corpus entries are persisted and shown to the owner, so they stay printable.
pub fn validate_corpus(corpus: &[String]) -> Result<(), RoutineError> {
    if corpus.len() > 64
        || corpus.iter().any(|input| {
            input.len() > 4096
                || contains_bidi_control(input)
                || input.chars().any(char::is_control)
        })
    {
        return Err(RoutineError::Validation(
            "corpus allows 64 printable inputs of at most 4096 bytes",
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CrashHit {
    pub input: String,
    pub exit_code: i32,
    pub signature: String,
    /// How many candidates were executed, including this one.
    pub probes: u32,
}

/// The first input of every distinct crash signature, and the number of hangs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FuzzReport {
    pub crashes: Vec<CrashHit>,
    pub hangs: u32,
}

pub fn fuzz(
    limits: &RunLimits,
    checkout: &Path,
    program: &str,
    inputs: &[String],
) -> Result<FuzzReport, RoutineError> {
    if !checkout.join(program).is_file() {
        return Err(RoutineError::NotFound(format!("fuzz program {program}")));
    }
    let mut report = FuzzReport {
        crashes: Vec::new(),
        hangs: 0,
    };
    for (index, input) in inputs.iter().enumerate() {
        let result = run_program(limits, checkout, program, std::slice::from_ref(input))?;
        if result.timed_out {
            report.hangs += 1;
            // Every further hang costs a full time limit.
            if report.hangs == 3 {
                break;
            }
        }
        if !result.crashed() {
            continue;
        }
        let signature = signature_of(&result);
        if report.crashes.iter().all(|hit| hit.signature != signature) {
            report.crashes.push(CrashHit {
                input: input.clone(),
                exit_code: result.exit_code,
                signature,
                probes: u32::try_from(index + 1).unwrap_or(u32::MAX),
            });
        }
    }
    Ok(report)
}

/// First non-empty stderr line, or the exit status when stderr is empty.
pub fn signature_of(result: &ExecResult) -> String {
    result
        .stderr
        .lines()
        .map(|line| {
            line.trim()
                .chars()
                .filter(|ch| !ch.is_control())
                .filter(|ch| !contains_bidi_control(ch.encode_utf8(&mut [0; 4])))
                .take(200)
                .collect::<String>()
        })
        .find(|line| !line.is_empty())
        .unwrap_or_else(|| format!("exit {}", result.exit_code))
}

/// Whether a replay shows the reported failure.
pub fn reproduces(result: &ExecResult, signature: &str) -> bool {
    result.exit_code != 0
        && !result.timed_out
        && !signature.is_empty()
        && (result.stderr.contains(signature) || signature_of(result) == signature)
}

pub fn materialize_seeded_app(root: &Path, seed: u64) -> Result<SeededApp, RoutineError> {
    gittool::init_repo(root)?;
    std::fs::create_dir_all(root.join("app"))?;
    write_executable(&root.join(APP_PROGRAM), SEEDED_MAIN)?;
    write_executable(&root.join(APP_TEST_PROGRAM), SEEDED_TEST)?;
    write_executable(&root.join(TEST_PROGRAM), FAILING_TEST)?;
    write_executable(&root.join(CI_PROGRAM), CI_SCRIPT)?;
    let commit = gittool::commit_all(root, "seed crash")?;
    Ok(SeededApp {
        repo: root.canonicalize()?,
        commit,
        seed,
        crash_input: "A".repeat(SEEDED_LIMIT + 1),
    })
}

fn write_executable(path: &Path, content: &str) -> Result<(), RoutineError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o755)
        .open(path)?;
    file.write_all(content.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_are_deterministic_distinct_and_start_with_the_corpus() {
        let corpus = vec!["from-owner".to_owned(), "0".to_owned()];
        let first = candidates(&corpus, 3, 40);
        assert_eq!(first, candidates(&corpus, 3, 40));
        assert_eq!(first.len(), 40);
        assert_eq!(first[0], "from-owner");
        assert_eq!(first.iter().collect::<BTreeSet<_>>().len(), 40);
        assert!(first.iter().any(|input| input.len() > SEEDED_LIMIT));
        validate_corpus(&first).expect("generated inputs stay printable");
    }

    #[test]
    fn a_small_budget_still_reaches_an_overlong_input_for_every_seed() {
        for seed in 0..32 {
            let inputs = candidates(&[], seed, 4);
            assert!(
                inputs.iter().any(|input| input.len() > SEEDED_LIMIT),
                "seed {seed} never probed past {SEEDED_LIMIT}"
            );
        }
        // One round is exactly the caller's input.
        assert_eq!(candidates(&["from-owner".into()], 9, 1), vec!["from-owner"]);
        // A corpus that fills the budget still leaves one over-long probe.
        let corpus: Vec<String> = (0..8).map(|n| format!("safe-{n}")).collect();
        for rounds in [2_u32, 4, 8] {
            let inputs = candidates(&corpus, 11, rounds);
            assert_eq!(inputs.len(), rounds as usize);
            assert_eq!(inputs[0], "safe-0");
            assert!(
                inputs.iter().any(|input| input.len() > SEEDED_LIMIT),
                "rounds {rounds} stayed short: {inputs:?}"
            );
            assert_eq!(inputs.iter().collect::<BTreeSet<_>>().len(), inputs.len());
        }
    }
}
