use knobler_learn::academy::Academy;
use knobler_learn::academy::exercise::{ExerciseError, Sandbox, builtin};
use knobler_learn::academy::lesson::{Depth, Event, EventKind};
use knobler_learn::academy::mastery::{DAY, Evidence};
use knobler_learn::academy::store;

fn ev(id: &str, kind: EventKind, text: &str) -> Event {
    Event {
        id: id.into(),
        kind,
        text: text.into(),
        at: 1000,
    }
}

fn tmp(name: &str) -> std::path::PathBuf {
    let p = std::path::PathBuf::from("/tmp").join(format!(
        "knobler-academy-test-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&p);
    p
}

#[test]
fn any_event_yields_three_hebrew_explanations_citing_it() {
    let mut a = Academy::new();
    for (i, (k, t)) in [
        (EventKind::Command, "git commit -m fix"),
        (EventKind::Error, "error[E0308]: mismatched types"),
        (EventKind::Decision, "chose rebase over merge"),
        (EventKind::Diff, "unrelated blob"),
    ]
    .into_iter()
    .enumerate()
    {
        let e = ev(&format!("evt-{i}"), k, t);
        let l = a.explain(&e, false).expect("lesson");
        for d in [Depth::Beginner, Depth::Practical, Depth::Advanced] {
            let s = l.at(d);
            assert!(s.contains(&e.id) && s.contains(t), "{s}");
            assert!(s.chars().any(|c| ('\u{05D0}'..='\u{05EA}').contains(&c)));
        }
        assert_ne!(l.beginner, l.advanced);
    }
}

#[test]
fn exercise_runs_in_disposable_project_and_progress_persists() {
    let root = tmp("ex");
    let mut a = Academy::new();
    let ex = &builtin()[0];
    assert!(
        a.run_exercise(ex, &root, &[("README.md", "first commit")], 5000)
            .unwrap()
    );
    assert!(
        !root.join("academy-git-readme").exists(),
        "sandbox destroyed"
    );
    let file = root.join("progress.txt");
    a.save(&file).unwrap();
    let b = Academy::load(&file).unwrap();
    assert_eq!(b.mastery.score("git"), 2);
    assert!(
        !a.run_exercise(ex, &root, &[("README.md", "nope")], 5001)
            .unwrap()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sandbox_cannot_escape_or_sit_in_a_repo() {
    let root = tmp("esc");
    let sb = Sandbox::create(&root, "x").unwrap();
    assert!(sb.write("../evil", "x").is_err());
    assert!(sb.write("/tmp/evil", "x").is_err());
    assert!(sb.write("", "x").is_err());
    assert!(sb.write(".knobler-academy-sandbox", "tamper").is_err());
    assert!(sb.read(".knobler-academy-sandbox").is_err());
    #[cfg(unix)]
    {
        let outside = tmp("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, sb.path().join("link")).unwrap();
        assert!(sb.write("link/f", "x").is_err());
        assert!(!outside.join("f").exists());
        let _ = std::fs::remove_dir_all(&outside);
    }
    // A nonexistent root inside a git work tree (this repo) is refused WITHOUT creating it.
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target-academy-test");
    assert!(!here.exists());
    assert!(Sandbox::create(&here, "x").is_err());
    assert!(
        !here.exists(),
        "rejected in-repo root must never be created on disk"
    );
    #[cfg(unix)]
    {
        let link_root = tmp("repo-link");
        std::fs::create_dir_all(&link_root).unwrap();
        let link_to_repo = link_root.join("repo");
        std::os::unix::fs::symlink(env!("CARGO_MANIFEST_DIR"), &link_to_repo).unwrap();
        let through_link = link_to_repo.join("should-never-exist");
        assert!(Sandbox::create(&through_link, "x").is_err());
        assert!(
            !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("should-never-exist")
                .exists()
        );
        let _ = std::fs::remove_dir_all(&link_root);
    }
    drop(sb);
    assert!(!root.join("academy-x").exists(), "drop cleans up sandbox");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn toggle_hides_all_teaching_but_keeps_data() {
    let mut a = Academy::new();
    a.mastery.record("git", Evidence::Asked, 0);
    a.set_enabled(false);
    assert!(
        a.explain(&ev("e1", EventKind::Command, "git status"), true)
            .is_none()
    );
    assert!(a.review_due(100 * DAY).is_empty());
    assert!(a.run_exercise(&builtin()[0], &tmp("off"), &[], 0).is_err());
    assert!(a.export().contains("m\tgit"));
    let file = tmp("tog");
    a.save(&file).unwrap();
    assert!(!Academy::load(&file).unwrap().enabled());
    a.set_enabled(true);
    assert!(
        a.explain(&ev("e1", EventKind::Command, "git status"), false)
            .is_some()
    );
    let _ = std::fs::remove_file(&file);
}

#[test]
fn mastered_concepts_stop_being_explained_unless_asked() {
    let mut a = Academy::new();
    let e = ev("e2", EventKind::Command, "git status");
    assert!(a.graph.detect(&e.text) == vec!["git".to_string()]);
    for _ in 0..6 {
        a.mastery.record("git", Evidence::Unaided, 0);
    }
    assert!(a.explain(&e, false).is_none());
    assert!(a.explain(&e, true).is_some());
}

#[test]
fn spaced_review_offers_weak_concepts_when_due() {
    let mut a = Academy::new();
    a.mastery.record("testing", Evidence::ExerciseWrong, 0);
    a.mastery.record("build", Evidence::Unaided, 0);
    assert!(a.review_due(0).is_empty());
    assert_eq!(a.review_due(DAY), vec!["testing".to_string()]);
    assert_eq!(
        a.review_due(2 * DAY),
        vec!["testing".to_string(), "build".to_string()]
    );
    assert_eq!(
        a.graph.prereq_order("review"),
        vec!["shell", "git", "testing"]
    );
}

#[test]
fn sandbox_refuses_to_replace_a_non_sandbox_directory() {
    let root = tmp("d1");
    let victim = root.join("academy-git-readme");
    std::fs::create_dir_all(&victim).unwrap();
    std::fs::write(victim.join("owner-notes.txt"), "keep").unwrap();
    let mut a = Academy::new();
    let r = a.run_exercise(&builtin()[0], &root, &[("README.md", "commit")], 5000);
    assert!(r.is_err());
    assert_eq!(
        std::fs::read_to_string(victim.join("owner-notes.txt")).unwrap(),
        "keep"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn cited_values_are_isolated_and_whole_text_cited_and_no_stale_cache() {
    let mut a = Academy::new();
    let l = a
        .explain(&ev("e1", EventKind::Command, "line1\ncargo build"), false)
        .unwrap();
    for d in [Depth::Beginner, Depth::Practical, Depth::Advanced] {
        let s = l.at(d);
        assert!(s.contains("\u{2068}e1\u{2069}"), "{s}");
        assert!(s.contains("\u{2068}line1 cargo build\u{2069}"), "{s}");
    }
    let l2 = a
        .explain(&ev("e1", EventKind::Command, "git push"), false)
        .unwrap();
    assert!(l2.beginner.contains("git push") && !l2.beginner.contains("cargo build"));
}

#[test]
fn run_exercise_cleans_up_sandbox_on_error() {
    let root = tmp("drop-err");
    let mut a = Academy::new();
    let ex = &builtin()[0];
    let err = a
        .run_exercise(ex, &root, &[("../escape", "bad")], 5000)
        .unwrap_err();
    assert!(matches!(err, ExerciseError::Escape(_)));
    assert!(
        !root.join(format!("academy-{}", ex.id)).exists(),
        "sandbox must be cleaned up when run_exercise fails"
    );
    assert_eq!(a.mastery.score(&ex.concept), 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn exercise_errors_follow_hebrew_ux_rules() {
    let errs = [
        ExerciseError::LearningOff,
        ExerciseError::Escape("../secret/file.rs".into()),
        ExerciseError::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "permission denied",
        )),
    ];
    for e in &errs {
        let msg = e.to_string();
        assert!(
            msg.chars().any(|c| ('\u{05D0}'..='\u{05EA}').contains(&c)),
            "{msg}"
        );
        // Balanced directional isolates whenever inserted values are present.
        assert_eq!(
            msg.matches('\u{2068}').count(),
            msg.matches('\u{2069}').count(),
            "{msg}"
        );
    }
    let esc_msg = errs[1].to_string();
    assert!(esc_msg.contains("\u{2068}../secret/file.rs\u{2069}"));
    let io_msg = errs[2].to_string();
    assert!(io_msg.contains("\u{2068}") && io_msg.contains("\u{2069}"));
}

#[test]
fn unmatched_event_yields_three_distinct_hebrew_depths() {
    let mut a = Academy::new();
    let e = ev("evt-free", EventKind::Decision, "opaque choice 42");
    let l = a.explain(&e, false).unwrap();
    assert!(l.concepts.is_empty());
    assert_ne!(l.beginner, l.practical);
    assert_ne!(l.practical, l.advanced);
    assert_ne!(l.beginner, l.advanced);
    assert_eq!(l.event_text, "opaque choice 42");
}

#[test]
fn mastered_concepts_excluded_from_spaced_review_until_weakened() {
    let mut a = Academy::new();
    for _ in 0..6 {
        a.mastery.record("git", Evidence::Unaided, 0);
    }
    assert!(a.mastery.is_mastered("git"));
    assert!(a.review_due(100 * DAY).is_empty());
    // Asking explicitly lowers score below mastery and schedules spaced review.
    let e = ev("e-ask", EventKind::Command, "git rebase main");
    assert!(a.explain(&e, true).is_some());
    assert!(!a.mastery.is_mastered("git"));
    assert_eq!(a.review_due(1000 + DAY), vec!["git".to_string()]);
}

#[test]
fn builtin_exercises_cover_all_concepts_and_leave_no_sandbox_behind() {
    let root = tmp("all-ex");
    let mut a = Academy::new();
    let exercises = builtin();
    for concept in a.graph.ids() {
        assert!(
            exercises.iter().any(|ex| ex.concept == concept),
            "missing starter exercise for concept {concept}"
        );
    }
    for (i, ex) in exercises.iter().enumerate() {
        let passed = a
            .run_exercise(
                ex,
                &root,
                &[(ex.expect_file.as_str(), ex.expect_contains.as_str())],
                1000 + i as u64,
            )
            .unwrap();
        assert!(passed, "exercise {} should pass", ex.id);
        assert!(!root.join(format!("academy-{}", ex.id)).exists());
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn store_rejects_corrupt_data_preserves_cr_and_respects_toggle() {
    let mut a = Academy::new();
    let e = ev("e-cr", EventKind::Diff, "line1\r\nline2\tcol");
    let l = a.explain(&e, false).unwrap();
    assert_eq!(l.event_text, "line1\r\nline2\tcol");
    let data = a.export();
    let mut b = store::deserialize(&data).unwrap();
    assert_eq!(b.cached_lesson("e-cr"), Some(&l));
    b.set_enabled(false);
    assert!(b.cached_lesson("e-cr").is_none());
    b.set_enabled(true);
    assert_eq!(b.cached_lesson("e-cr"), Some(&l));

    assert!(store::deserialize("knobler-academy v1\nenabled\tmaybe\n").is_err());
    assert!(store::deserialize("knobler-academy v1\nm\tgit\t1\t99\t0\n").is_err());
}

fn unescape_json_str(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next().expect("escape") {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = (0..4).map(|_| chars.next().expect("u4")).collect();
                    let code = u32::from_str_radix(&hex, 16).expect("hex");
                    out.push(char::from_u32(code).expect("scalar"));
                }
                other => panic!("unexpected escape \\{other}"),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn extract_json_field(block: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\": \"");
    let start = block.find(&needle)? + needle.len();
    let bytes = block.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return Some(unescape_json_str(&block[start..i]));
        }
        i += 1;
    }
    None
}

fn decode_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex byte"))
        .collect()
}

#[test]
fn hebrew_corpus_fixtures_preserve_bytes_isolates_and_roundtrip_store() {
    let corpus_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/hebrew/corpus.json");
    let json = std::fs::read_to_string(&corpus_path).expect("read Hebrew corpus");
    let chunks: Vec<&str> = json.split("\n    {\n").skip(1).collect();
    assert!(
        chunks.len() >= 20,
        "expected full Hebrew corpus, got {}",
        chunks.len()
    );

    let mut a = Academy::new();
    let mut checked = 0usize;
    for chunk in chunks {
        let id = extract_json_field(chunk, "id").expect("fixture id");
        let logical = extract_json_field(chunk, "logical").expect("fixture logical");
        let expected_hex =
            extract_json_field(chunk, "copy_utf8_hex").expect("fixture copy_utf8_hex");
        let expected_bytes = decode_hex(&expected_hex);
        assert_eq!(
            logical.as_bytes(),
            expected_bytes.as_slice(),
            "fixture {id}"
        );

        let event = ev(&format!("heb-{id}"), EventKind::Command, &logical);
        let lesson = a.explain(&event, false).expect("lesson for fixture");

        // Rule 5: logical bytes are sacred — no isolates or modifications in event_text.
        assert_eq!(
            lesson.event_text.as_bytes(),
            expected_bytes.as_slice(),
            "bytes altered for {id}"
        );
        assert!(
            !lesson.event_text.contains('\u{2068}') && !lesson.event_text.contains('\u{2069}'),
            "isolates leaked into logical text for {id}"
        );

        // Rule 2 & 3: RTL start, Hebrew text, balanced FSI/PDI isolates in all three depths.
        for d in [Depth::Beginner, Depth::Practical, Depth::Advanced] {
            let text = lesson.at(d);
            let first = text.chars().next().expect("non-empty");
            assert!(
                ('\u{05D0}'..='\u{05EA}').contains(&first),
                "depth {d:?} for {id} must start with Hebrew for RTL base direction: {text}"
            );
            assert!(text.contains(&format!("\u{2068}heb-{id}\u{2069}")));
            assert_eq!(
                text.matches('\u{2068}').count(),
                text.matches('\u{2069}').count(),
                "unbalanced isolates for {id}: {text}"
            );
        }
        assert_ne!(lesson.beginner, lesson.practical);
        assert_ne!(lesson.practical, lesson.advanced);
        checked += 1;
    }
    assert_eq!(checked, 22);

    // Every fixture lesson must round-trip byte-for-byte through persistence.
    let serialized = a.export();
    let restored = store::deserialize(&serialized).expect("deserialize corpus lessons");
    for id in [
        "plain",
        "niqqud",
        "cantillation",
        "final-letters",
        "prefixes",
        "path",
        "url",
        "version",
        "model",
        "command",
        "english-first",
        "digit-first",
        "nested",
        "bullet-list",
        "numbered-list",
        "table",
        "code",
        "diff",
        "terminal",
        "identifier",
        "emoji",
        "date-currency",
    ] {
        let key = format!("heb-{id}");
        assert_eq!(
            restored.cached_lesson(&key),
            a.cached_lesson(&key),
            "round-trip mismatch for {id}"
        );
    }
}
