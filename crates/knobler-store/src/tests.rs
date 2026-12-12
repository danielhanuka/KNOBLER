use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use rusqlite::ErrorCode;
use std::io;

use super::*;

const HEBREW: &str = "שָׁלוֹם, עוֹלָם! build42";
const AT: &str = "2026-12-06T00:00:00Z";

fn change<'a>(id: &'a str, op: &'a str, rev: i64, payload: &'a [u8]) -> Change<'a> {
    Change {
        project_id: "project",
        entity_type: EntityType::Step,
        entity_id: id,
        expected_rev: rev,
        kind: "step.running",
        at: AT,
        causation_op_id: op,
        complete_step: false,
        payload,
        search_text: None,
    }
}

fn done<'a>(id: &'a str, op: &'a str, payload: &'a [u8]) -> Change<'a> {
    Change {
        kind: "step.done",
        complete_step: true,
        ..change(id, op, 1, payload)
    }
}

#[test]
fn crash_writer_child() -> Result<()> {
    let Some(root) = std::env::var_os("KNOBLER_T07_CRASH_ROOT") else {
        return Ok(());
    };
    let mut store = Store::open(Path::new(&root))?;
    let payload = vec![0x41; INLINE_LIMIT + 1];
    store.append_before_commit(done("leaf", "complete-leaf", &payload), || {
        println!("TRANSACTION READY");
        std::io::stdout().flush()?;
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        Err(Error::Invalid("crash probe parent exited"))
    })?;
    unreachable!()
}

#[test]
fn fifty_seeded_sigkill_trials() -> Result<()> {
    use std::os::unix::process::ExitStatusExt;

    for seed in 0..50u64 {
        let root = tempfile::tempdir()?;
        let mut store = Store::open(root.path())?;
        let mut events = Vec::new();
        // Each chain node is completed before its successor runs. Vary the
        // depth and payload across trials using a deterministic seed.
        let mixed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let depth = 1 + ((mixed >> 32) % 7);
        for node in 0..depth {
            let id = format!("parent-{node}");
            let start = format!("start-{node}");
            let finish = format!("done-{node}");
            let payload = format!(
                "seed={seed}; dependency={}",
                node.checked_sub(1)
                    .map_or("root".to_owned(), |parent| format!("parent-{parent}"))
            );
            events.push(store.append(change(&id, &start, 0, payload.as_bytes()))?);
            events.push(store.append(done(&id, &finish, payload.as_bytes()))?);
        }
        events.push(store.append(change("leaf", "start-leaf", 0, b"running"))?);

        let mut child = Command::new(std::env::current_exe()?)
            .args(["--exact", "tests::crash_writer_child", "--nocapture"])
            .env("KNOBLER_T07_CRASH_ROOT", root.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let ready = BufReader::new(child.stdout.take().unwrap())
            .lines()
            .any(|line| line.is_ok_and(|line| line == "TRANSACTION READY"));
        child.kill()?;
        assert_eq!(child.wait()?.signal(), Some(9), "seed {seed}");
        assert!(
            ready,
            "seed {seed}: child never reached the commit boundary"
        );
        drop(store);

        let mut store = Store::open(root.path())?;
        assert_eq!(store.audit_verify()?, events.len() as i64, "seed {seed}");
        assert_eq!(store.events_after(0, 100)?, events, "seed {seed}");
        store.rebuild_indexes()?;
        assert_eq!(
            store.state("project", EntityType::Step, "leaf")?,
            events.last().cloned()
        );
        for node in 0..depth {
            let id = format!("parent-{node}");
            assert!(matches!(
                store.append(change(&id, "retry-parent", 2, b"duplicate")),
                Err(Error::CompletedStep)
            ));
        }
        let payload = vec![0x41; INLINE_LIMIT + 1];
        let completed = store.append(done("leaf", "complete-leaf", &payload))?;
        assert_eq!(
            store.append(done("leaf", "complete-leaf", &payload))?,
            completed
        );
        assert!(matches!(
            store.append(change("leaf", "retry-leaf", 2, b"again")),
            Err(Error::CompletedStep)
        ));
        assert_eq!(store.audit_verify()?, events.len() as i64 + 1);
        assert_eq!(store.read_payload(&completed.payload)?, payload);
    }
    println!(
        "50 seeded SIGKILL trials: committed events preserved, no duplicate step, chain and references verified"
    );
    Ok(())
}

#[test]
fn sqlite_full_rolls_back() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut store = Store::open(root.path())?;
    let before = store.append(change("leaf", "start", 0, b"running"))?;
    let page_count: u32 = store
        .db
        .pragma_query_value(None, "page_count", |row| row.get(0))?;
    store.db.pragma_update(None, "max_page_count", page_count)?;
    let payload = vec![0x42; INLINE_LIMIT + 1];
    let search_text = "x".repeat(INLINE_LIMIT);
    let error = store
        .append(Change {
            search_text: Some(&search_text),
            ..done("leaf", "complete", &payload)
        })
        .unwrap_err();
    assert!(
        matches!(error, Error::Sqlite(rusqlite::Error::SqliteFailure(e, _))
        if e.code == ErrorCode::DiskFull),
        "{error:?}"
    );
    drop(store);
    let store = Store::open(root.path())?;
    assert_eq!(
        store.state("project", EntityType::Step, "leaf")?,
        Some(before)
    );
    assert_eq!(store.audit_verify()?, 1);
    assert_eq!(store.events_after(1, 10)?, []);
    assert!(store.search("project", "x", 10)?.is_empty());
    println!("SQLITE_FULL: no completion, event, search entry or dangling reference committed");
    Ok(())
}

#[test]
fn audit_detects_row_tampering() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut store = Store::open(root.path())?;
    store.append(change("leaf", "start", 0, b"running"))?;
    store.append(done("leaf", "complete", b"done"))?;
    assert!(
        store
            .db
            .execute("UPDATE journal SET kind='ordinary' WHERE seq=1", [])
            .is_err()
    );
    store
        .db
        .execute_batch("DROP TRIGGER journal_no_update; DROP TRIGGER journal_no_delete;")?;
    let fields = [
        "seq=3",
        "project_id='another'",
        "entity_type='attempt'",
        "entity_id='other'",
        "rev=2",
        "kind='different'",
        "at='2026-01-01'",
        "causation_op_id='changed'",
        "completed=1",
        "search_text='altered'",
        "inline_payload=X'02'",
        "prev_hash=randomblob(32)",
        "hash=randomblob(32)",
    ];
    for field in fields {
        let tx = store.db.transaction()?;
        tx.execute_batch("PRAGMA defer_foreign_keys=ON;")?;
        tx.execute(&format!("UPDATE journal SET {field} WHERE seq=1"), [])?;
        assert!(
            verify(&tx, &store.attachments, |_| Ok(())).is_err(),
            "{field}"
        );
        tx.rollback()?;
    }
    store
        .db
        .execute_batch("DELETE FROM entity_state; DELETE FROM journal WHERE seq=2;")?;
    assert!(matches!(
        store.audit_verify(),
        Err(Error::Integrity("journal head"))
    ));
    println!("Audit rejected 13 event-field mutations and tail deletion");
    Ok(())
}

#[test]
fn large_output_survives_export_restore_and_replay() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut store = Store::open(&root.path().join("live"))?;
    assert!(
        store
            .sqlite_build()?
            .compile_options
            .iter()
            .any(|option| option == "ENABLE_FTS5")
    );
    let inline = vec![0x42; INLINE_LIMIT];
    let first = store.append(change("leaf", "start", 0, &inline))?;
    assert_eq!(first.payload, Payload::Inline(inline));
    let output = vec![0x41; 50_000_000];
    let event = store.append(Change {
        search_text: Some(HEBREW),
        ..done("leaf", "complete", &output)
    })?;
    let Payload::Attachment(hash) = event.payload else {
        panic!("large payload was inlined");
    };
    let (inline_size, address_size): (Option<i64>, i64) = store.db.query_row(
        "SELECT length(inline_payload), length(attachment) FROM journal WHERE seq=?1",
        [event.seq],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    assert_eq!((inline_size, address_size), (None, 32));
    let package = root.path().join("export");
    store.export(&package)?;
    let restored_path = root.path().join("restored");
    fs::create_dir(&restored_path)?;
    let restored = Store::restore(&package, &restored_path)?;
    assert_eq!(restored.audit_verify()?, 2);
    assert_eq!(restored.events_after(0, 10)?, [first, event.clone()]);
    assert_eq!(restored.read_payload(&event.payload)?, output);
    assert_eq!(restored.search("project", "שלום עולם", 10)?, [event]);
    fs::write(
        package.join("attachments").join(cas::name(&hash)),
        b"corrupt",
    )?;
    let rejected = root.path().join("rejected");
    assert!(Store::restore(&package, &rejected).is_err());
    assert!(!rejected.exists());
    println!(
        "50,000,000 bytes: 32-byte address, replay and round-trip export verified, corrupt export rejected"
    );
    println!("Output SHA-256: {}", cas::name(&hash));
    Ok(())
}

#[test]
fn hebrew_index_rebuild_and_scope() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut store = Store::open(root.path())?;
    let original = store.append(Change {
        search_text: Some(HEBREW),
        ..change("leaf", "start", 0, HEBREW.as_bytes())
    })?;
    store.append(Change {
        project_id: "other",
        search_text: Some(HEBREW),
        ..change("leaf", "other-start", 0, HEBREW.as_bytes())
    })?;
    store
        .db
        .execute_batch("DELETE FROM journal_search; DELETE FROM entity_state;")?;
    store.rebuild_indexes()?;
    for query in ["שלום", "שלומ", "שָׁלוֹם", "שלום עולם", "build42"] {
        let matches = store.search("project", query, 10)?;
        assert_eq!(
            matches.as_slice(),
            std::slice::from_ref(&original),
            "{query}"
        );
        assert_eq!(matches[0].search_text.as_deref(), Some(HEBREW));
        assert_eq!(store.read_payload(&matches[0].payload)?, HEBREW.as_bytes());
    }
    assert!(store.search("stranger", "שלום", 10)?.is_empty());
    println!(
        "Hebrew search: niqqud removed, final letters folded, project scoped, original bytes preserved"
    );
    Ok(())
}

#[test]
fn sqlite_build_evidence() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let build = store.sqlite_build()?;
    assert!(
        build
            .compile_options
            .iter()
            .any(|option| option == "ENABLE_FTS5")
    );
    println!(
        "SQLite {}\nSource ID: {}\nCompile options: {}",
        build.version,
        build.source_id,
        build.compile_options.join(", ")
    );
    Ok(())
}

fn table_counts(store: &Store) -> Result<[i64; 3]> {
    let mut counts = [0; 3];
    for (slot, table) in counts
        .iter_mut()
        .zip(["journal", "entity_state", "journal_search"])
    {
        *slot = store
            .db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })?;
    }
    Ok(counts)
}

fn all_bytes(dir: &Path, out: &mut Vec<u8>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            all_bytes(&path, out)?;
        } else {
            out.extend(fs::read(&path)?);
        }
    }
    Ok(())
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// T12 / CORE-06: fresh project with Hebrew text, evidence and an attachment,
/// exported with the online backup API and restored into an empty data root.
#[test]
fn core06_export_restore_round_trip() -> Result<()> {
    // Sidecar marker only. A token-shaped value is counted by the repo secret scanner.
    const SECRET: &str = "knobler-sidecar-omit-marker";
    const TITLE: &str = "פרויקט חדש: בדיקת גיבוי ושחזור";
    const NOTE: &str = "הַשְׁלָמַת שָׁלָב עִם רְאָיוֹת וְקֹבֶץ מְצֹרָף";
    let root = tempfile::tempdir()?;
    let live = root.path().join("live");
    let mut store = Store::open(&live)?;
    // A credential misplaced next to the data root must never travel in an export.
    fs::write(live.join("credentials.json"), SECRET)?;

    let mut appended = Vec::new();
    appended.push(store.append(Change {
        entity_type: EntityType::Project,
        kind: "project.created",
        search_text: Some(TITLE),
        ..change("project", "op-project", 0, TITLE.as_bytes())
    })?);
    appended.push(store.append(Change {
        search_text: Some(NOTE),
        ..change("step-1", "op-step-start", 0, NOTE.as_bytes())
    })?);
    let evidence = format!(
        "ראיה: cargo test -> 7 passed\n{}",
        "שורת יומן\n".repeat(8_000)
    );
    assert!(evidence.len() > INLINE_LIMIT);
    appended.push(store.append(Change {
        entity_type: EntityType::Receipt,
        kind: "evidence.recorded",
        search_text: Some("ראיה: cargo test"),
        ..change("receipt-1", "op-evidence", 0, evidence.as_bytes())
    })?);
    let attachment: Vec<u8> = (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect();
    appended.push(store.append(Change {
        search_text: Some("קובץ מצורף: diagram.png"),
        ..done("step-1", "op-step-done", &attachment)
    })?);
    for (device, op) in [("iphone", "op-pair-1"), ("old-mac", "op-pair-2")] {
        appended.push(store.append(Change {
            entity_type: EntityType::Grant,
            kind: "device.pair",
            ..change(device, op, 0, b"keychain-ref-only")
        })?);
    }
    appended.push(store.append(Change {
        entity_type: EntityType::Grant,
        kind: "device.revoke",
        ..change("old-mac", "op-revoke", 1, b"revoked")
    })?);

    let package = root.path().join("export");
    let manifest = store.export(&package)?;
    assert_eq!(manifest.format, EXPORT_FORMAT);
    let source = store.inventory()?;
    assert_eq!(manifest.inventory, source);
    assert_eq!(source.events, appended.len() as i64);
    assert_eq!(source.attachments.len(), 2);
    assert_eq!(
        source.re_pair,
        ["provider-sign-ins", "device-keys", "device:iphone"]
    );
    let mut exported = Vec::new();
    all_bytes(&package, &mut exported)?;
    assert!(
        !contains(&exported, SECRET.as_bytes()),
        "secret leaked into export"
    );
    let mut names: Vec<_> = fs::read_dir(&package)?
        .map(|e| e.map(|e| e.file_name().into_string().unwrap()))
        .collect::<io::Result<_>>()?;
    names.sort();
    assert_eq!(names, ["attachments", "journal.sqlite3", "manifest.txt"]);
    println!(
        "Manifest:\n{}",
        fs::read_to_string(package.join("manifest.txt"))?
    );

    let empty = root.path().join("restored");
    fs::create_dir(&empty)?;
    let restored = Store::restore(&package, &empty)?;
    assert!(!empty.join("credentials.json").exists());
    assert_eq!(restored.inventory()?, source);
    assert_eq!(table_counts(&restored)?, table_counts(&store)?);
    assert_eq!(restored.audit_verify()?, appended.len() as i64);
    let history = restored.events_after(0, 100)?;
    assert_eq!(history, appended);
    assert_eq!(history, store.events_after(0, 100)?);
    for (event, original) in history.iter().zip(&appended) {
        assert_eq!(event.hash, original.hash);
        assert_eq!(
            restored.read_payload(&event.payload)?,
            store.read_payload(&original.payload)?
        );
    }
    assert_eq!(history[0].search_text.as_deref(), Some(TITLE));
    assert_eq!(restored.read_payload(&history[1].payload)?, NOTE.as_bytes());
    assert_eq!(restored.search("project", "שלב", 10)?, [history[1].clone()]);
    assert_eq!(
        restored.search("project", "פרויקט חדש", 10)?,
        [history[0].clone()]
    );
    assert_eq!(restored.read_payload(&history[3].payload)?, attachment);
    for (hash, _) in &source.attachments {
        let bytes = fs::read(empty.join("attachments").join(cas::name(hash)))?;
        assert_eq!(&Hash::from(Sha256::digest(&bytes)), hash);
    }
    println!(
        "Round trip: {} events, head {}, {} attachments, table counts {:?}, Hebrew history readable",
        source.events,
        cas::name(&source.head_hash),
        source.attachments.len(),
        table_counts(&restored)?
    );
    drop(restored);

    // Every corruption must be rejected and leave the destination absent.
    type Corrupt = fn(&Path) -> Result<()>;
    let cases: [(&str, Corrupt); 9] = [
        ("journal byte flipped", |p| {
            let j = p.join("journal.sqlite3");
            let mut b = fs::read(&j)?;
            let at = b.len() / 2;
            b[at] ^= 1;
            Ok(fs::write(j, b)?)
        }),
        ("journal truncated", |p| {
            let j = p.join("journal.sqlite3");
            let b = fs::read(&j)?;
            Ok(fs::write(j, &b[..b.len() / 2])?)
        }),
        ("attachment byte flipped", |p| {
            for e in fs::read_dir(p.join("attachments"))? {
                let path = e?.path();
                let mut b = fs::read(&path)?;
                b[100] ^= 1;
                fs::write(path, b)?;
            }
            Ok(())
        }),
        ("attachment missing", |p| {
            let first = fs::read_dir(p.join("attachments"))?.next().unwrap()?;
            Ok(fs::remove_file(first.path())?)
        }),
        ("extra attachment", |p| {
            Ok(fs::write(p.join("attachments").join("extra"), b"x")?)
        }),
        ("extra file in archive", |p| {
            Ok(fs::write(p.join("credentials.json"), b"{}")?)
        }),
        ("manifest version changed", |p| {
            let m = p.join("manifest.txt");
            let t = fs::read_to_string(&m)?.replace("export v1", "export v2");
            Ok(fs::write(m, t)?)
        }),
        ("manifest event count edited", |p| {
            let m = p.join("manifest.txt");
            let t = fs::read_to_string(&m)?.replace("events 7", "events 6");
            Ok(fs::write(m, t)?)
        }),
        ("history rewritten with forged checksum", |p| {
            let j = p.join("journal.sqlite3");
            {
                let db = Connection::open(&j)?;
                db.execute_batch(
                    "DROP TRIGGER journal_no_update;
                     UPDATE journal SET search_text='היסטוריה מזויפת' WHERE seq=1;
                     PRAGMA journal_mode=DELETE;",
                )?;
            }
            let m = p.join("manifest.txt");
            let text = fs::read_to_string(&m)?;
            let old = text.lines().nth(1).unwrap().to_owned();
            let mut digest = Sha256::new();
            io::copy(&mut File::open(&j)?, &mut digest)?;
            let new = format!(
                "sha256 journal.sqlite3 {}",
                cas::name(&digest.finalize().into())
            );
            Ok(fs::write(m, text.replace(&old, &new))?)
        }),
    ];
    for (index, (label, corrupt)) in cases.iter().enumerate() {
        let copy = root.path().join(format!("corrupt-{index}"));
        copy_dir(&package, &copy)?;
        corrupt(&copy)?;
        let target = root.path().join(format!("rejected-{index}"));
        let error = Store::restore(&copy, &target).err();
        assert!(error.is_some(), "{label}: corrupt archive accepted");
        assert!(!target.exists(), "{label}: destination created");
        println!("Rejected ({label}): {}", error.unwrap());
    }
    Ok(())
}

fn write_rel(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn skill_md(name: &str, token: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: \"מיומנות {name}\"\nversion: \"1\"\ntests:\n  - {name}-ok\nenabled: true\n---\n\n{token}\n"
    )
}

fn skill_test(name: &str, token: &str) -> String {
    format!(
        "id: {name}-ok\nversion: \"1\"\nsubject_kind: skill\nsubject_id: {name}\ncontains:\n  - {token}\nrequires_description: true\nrequires_name: true\n"
    )
}

struct MemorySnap {
    id: String,
    text: String,
    hash: String,
    score_bits: u64,
}

/// T46: export v2 restores the registry digest, memory query results and hashes.
#[test]
fn export_v2_restores_registry_memory_and_hashes() -> Result<()> {
    use knobler_harness::Registry;
    use knobler_memory::{
        Actor, Kind as MemoryKind, MemoryStore, NewMemory, Reader, Scope, Source, Visibility,
    };

    const OMITTED: &str = "knobler-export-omit-sidecar-file-77331";
    const TITLE: &str = "פרויקט חדש: בדיקת גיבוי ושחזור";
    const NOTE: &str = "הַשְׁלָמַת שָׁלָב עִם רְאָיוֹת וְקֹבֶץ מְצֹרָף";
    let root = tempfile::tempdir()?;
    let live = root.path().join("live");
    let mut store = Store::open(&live)?;
    assert_eq!(store.format_version()?, FORMAT_V1);
    fs::write(live.join("credentials.json"), OMITTED)?;

    let mut appended = Vec::new();
    appended.push(store.append(Change {
        entity_type: EntityType::Project,
        kind: "project.created",
        search_text: Some(TITLE),
        ..change("project", "op-project", 0, TITLE.as_bytes())
    })?);
    appended.push(store.append(Change {
        search_text: Some(NOTE),
        ..change("step-1", "op-step-start", 0, NOTE.as_bytes())
    })?);
    let attachment: Vec<u8> = (0..80_000u32).map(|i| (i % 251) as u8).collect();
    assert!(attachment.len() > INLINE_LIMIT);
    appended.push(store.append(Change {
        search_text: Some("קובץ מצורף"),
        ..done("step-1", "op-step-done", &attachment)
    })?);
    appended.push(store.append(Change {
        entity_type: EntityType::Grant,
        kind: "device.pair",
        ..change("iphone", "op-pair", 0, b"keychain-ref-only")
    })?);

    let global = root.path().join("harness-global");
    let project = root.path().join("harness-project");
    let state = root.path().join("harness-state");
    fs::create_dir(&global)?;
    fs::create_dir(&project)?;
    write_rel(&global, "AGENTS.md", "# הוראות כלליות\n");
    write_rel(
        &project,
        "AGENTS.md",
        "# הוראות פרויקט\nשומרים היסטוריה בעברית\n",
    );
    write_rel(
        &project,
        "skills/restore/SKILL.md",
        &skill_md("restore", "RESTORE_TOKEN"),
    );
    write_rel(
        &project,
        "tests/restore-ok.yaml",
        &skill_test("restore", "RESTORE_TOKEN"),
    );
    let (digest, canonical) = {
        let mut registry = Registry::open(&global, &project, &state).expect("registry");
        registry.reconcile().expect("reconcile");
        let effective = registry.effective();
        assert!(effective.canonical.contains("restore"));
        (effective.digest.clone(), effective.canonical.clone())
    };

    let memory_path = root.path().join("memory.sqlite3");
    let reader = Reader::Owner {
        project: Some("project".into()),
    };
    let (queries, listed) = {
        let mut memory = MemoryStore::open(&memory_path).expect("memory");
        memory
            .write(NewMemory {
                scope: Scope::Project("project".into()),
                kind: MemoryKind::Decision,
                text: "הַחְלָטָה: שומרים את היסטוריית השחזור בעברית",
                source: Source::Owner,
                author: Actor::Owner,
                at: AT,
                visibility: Visibility::Agents,
                tainted_inputs: vec![],
            })
            .expect("decision");
        memory
            .write(NewMemory {
                scope: Scope::Owner,
                kind: MemoryKind::Preference,
                text: "הבעלים מעדיף דוחות קצרים בעברית.",
                source: Source::Owner,
                author: Actor::Owner,
                at: AT,
                visibility: Visibility::Agents,
                tainted_inputs: vec![],
            })
            .expect("preference");
        let snap = |hits: Vec<knobler_memory::Hit>| {
            hits.into_iter()
                .map(|hit| MemorySnap {
                    id: hit.memory.id,
                    text: hit.memory.text,
                    hash: hit.memory.text_sha256,
                    score_bits: hit.score.to_bits(),
                })
                .collect::<Vec<_>>()
        };
        let queries = [
            (
                "החלטה",
                snap(memory.search(&reader, "החלטה", 10).expect("q1")),
            ),
            (
                "דוחות",
                snap(memory.search(&reader, "דוחות", 10).expect("q2")),
            ),
            (
                "עברית",
                snap(memory.search(&reader, "עברית", 10).expect("q3")),
            ),
        ];
        assert!(!queries[0].1.is_empty(), "decision query missed");
        assert!(!queries[1].1.is_empty(), "preference query missed");
        assert!(queries[2].1.len() >= 2, "shared Hebrew query missed");
        let listed = memory
            .list(&reader, None)
            .expect("list")
            .into_iter()
            .map(|item| (item.id, item.text, item.text_sha256))
            .collect::<Vec<_>>();
        assert_eq!(listed.len(), 2);
        (queries, listed)
    };

    let package = root.path().join("export");
    let manifest = store.export_bundle(
        &package,
        Bundle {
            global: &global,
            project: &project,
            state: &state,
            canonical: &canonical,
            memory: &memory_path,
        },
    )?;
    assert_eq!(manifest.format, EXPORT_FORMAT_V2);
    assert_eq!(manifest.harness_digest.as_deref(), Some(digest.as_str()));
    assert_eq!(manifest.inventory, store.inventory()?);
    assert_eq!(
        manifest.inventory.re_pair,
        ["provider-sign-ins", "device-keys", "device:iphone"]
    );
    assert_eq!(manifest.inventory.attachments.len(), 1);
    let mut names = fs::read_dir(&package)?
        .map(|entry| entry.map(|entry| entry.file_name().into_string().unwrap()))
        .collect::<io::Result<Vec<_>>>()?;
    names.sort();
    assert_eq!(
        names,
        [
            "attachments",
            "harness",
            "harness-manifest.txt",
            "journal.sqlite3",
            "manifest.txt",
            "memory.sqlite3"
        ]
    );
    let mut exported = Vec::new();
    all_bytes(&package, &mut exported)?;
    assert!(
        !contains(&exported, OMITTED.as_bytes()),
        "sidecar file leaked into export"
    );
    assert_eq!(
        fs::read_to_string(package.join("harness-manifest.txt"))?,
        canonical
    );
    println!(
        "Export v2:\n{}",
        fs::read_to_string(package.join("manifest.txt"))?
    );

    let empty = root.path().join("restored");
    fs::create_dir(&empty)?;
    let restored = Store::restore(&package, &empty)?;
    assert!(!empty.join("credentials.json").exists());
    assert_eq!(restored.inventory()?, store.inventory()?);
    assert_eq!(restored.audit_verify()?, appended.len() as i64);
    assert_eq!(restored.events_after(0, 10)?, appended);
    assert_eq!(restored.format_version()?, FORMAT_V1);
    assert_eq!(
        restored.search("project", "שלב", 10)?,
        [appended[1].clone()]
    );
    assert_eq!(
        restored.search("project", "פרויקט חדש", 10)?,
        [appended[0].clone()]
    );
    assert_eq!(restored.read_payload(&appended[2].payload)?, attachment);
    for (hash, size) in &manifest.inventory.attachments {
        let bytes = fs::read(empty.join("attachments").join(cas::name(hash)))?;
        assert_eq!(bytes.len() as u64, *size);
        assert_eq!(&Hash::from(Sha256::digest(&bytes)), hash);
    }

    let mut restored_registry = Registry::open(
        &empty.join("harness/global"),
        &empty.join("harness/project"),
        &empty.join("harness/state"),
    )
    .expect("restored registry");
    assert_eq!(restored_registry.effective().digest, digest);
    assert_eq!(restored_registry.effective().canonical, canonical);
    restored_registry.reconcile().expect("restored reconcile");
    assert_eq!(restored_registry.effective().digest, digest);

    let restored_memory =
        MemoryStore::open(&empty.join("memory.sqlite3")).expect("restored memory");
    let restored_listed = restored_memory
        .list(&reader, None)
        .expect("restored list")
        .into_iter()
        .map(|item| (item.id, item.text, item.text_sha256))
        .collect::<Vec<_>>();
    assert_eq!(restored_listed, listed);
    for (query, expected) in &queries {
        let hits = restored_memory
            .search(&reader, query, 10)
            .expect("restored search");
        let got = hits
            .iter()
            .map(|hit| MemorySnap {
                id: hit.memory.id.clone(),
                text: hit.memory.text.clone(),
                hash: hit.memory.text_sha256.clone(),
                score_bits: hit.score.to_bits(),
            })
            .collect::<Vec<_>>();
        assert_eq!(got.len(), expected.len(), "{query}");
        for (left, right) in got.iter().zip(expected) {
            assert_eq!(left.id, right.id, "{query}");
            assert_eq!(left.text, right.text, "{query}");
            assert_eq!(left.hash, right.hash, "{query}");
            assert_eq!(left.score_bits, right.score_bits, "{query}");
        }
    }
    println!(
        "Restored registry digest {digest}, {} memory rows, head {}, {} attachments",
        listed.len(),
        cas::name(&manifest.inventory.head_hash),
        manifest.inventory.attachments.len()
    );
    drop(restored);
    drop(restored_memory);

    type Corrupt = fn(&Path) -> Result<()>;
    let cases: [(&str, Corrupt); 5] = [
        ("harness byte flipped", |p| {
            let file = p.join("harness/project/AGENTS.md");
            let mut bytes = fs::read(&file)?;
            let last = bytes.len() - 1;
            bytes[last] ^= 1;
            Ok(fs::write(file, bytes)?)
        }),
        ("memory byte flipped", |p| {
            let file = p.join("memory.sqlite3");
            let mut bytes = fs::read(&file)?;
            let at = bytes.len() / 2;
            bytes[at] ^= 1;
            Ok(fs::write(file, bytes)?)
        }),
        ("harness digest replaced", |p| {
            let manifest = p.join("manifest.txt");
            let text = fs::read_to_string(&manifest)?;
            let mut lines = text.lines().map(str::to_owned).collect::<Vec<_>>();
            for line in &mut lines {
                if let Some(rest) = line.strip_prefix("harness-manifest ") {
                    let (_hex, size) = rest.split_once(' ').unwrap();
                    *line = format!("harness-manifest {} {size}", "ab".repeat(32));
                }
            }
            Ok(fs::write(manifest, format!("{}\n", lines.join("\n")))?)
        }),
        ("extra archive file", |p| {
            Ok(fs::write(p.join("credentials.json"), OMITTED)?)
        }),
        ("manifest version changed", |p| {
            let manifest = p.join("manifest.txt");
            let text = fs::read_to_string(&manifest)?.replace("export v2", "export v9");
            Ok(fs::write(manifest, text)?)
        }),
    ];
    for (index, (label, corrupt)) in cases.iter().enumerate() {
        let copy = root.path().join(format!("corrupt-{index}"));
        copy_dir(&package, &copy)?;
        corrupt(&copy)?;
        let target = root.path().join(format!("rejected-{index}"));
        let error = Store::restore(&copy, &target).err();
        assert!(error.is_some(), "{label}: corrupt archive accepted");
        assert!(!target.exists(), "{label}: destination created");
        println!("Rejected ({label}): {}", error.unwrap());
    }
    Ok(())
}

/// T46: a failed format migration leaves the previous journal usable.
#[test]
fn failed_migration_keeps_prior_version() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut store = Store::open(root.path())?;
    assert_eq!(store.format_version()?, FORMAT_V1);
    let event = store.append(Change {
        search_text: Some(HEBREW),
        ..change("leaf", "start", 0, HEBREW.as_bytes())
    })?;
    let blob = vec![0x5a; INLINE_LIMIT + 32];
    let attached = store.append(Change {
        search_text: Some("קובץ מצורף לשחזור"),
        ..done("leaf", "complete", &blob)
    })?;
    let Payload::Attachment(hash) = attached.payload else {
        panic!("attachment was inlined");
    };
    drop(store);

    let probe = Store::migrate_checked(root.path(), |_| Err(Error::Invalid("migration probe")));
    let probe = probe.err().expect("probe must fail the migration");
    println!("Rejected (migration probe): {probe}");
    assert!(!root.path().join("journal.sqlite3.prior").exists());
    let store = Store::open(root.path())?;
    assert_eq!(store.format_version()?, FORMAT_V1);
    assert!(
        store
            .db
            .query_row("SELECT version FROM store_format", [], |row| {
                row.get::<_, i64>(0)
            })
            .is_err(),
        "failed migration published store_format"
    );
    assert_eq!(store.audit_verify()?, 2);
    assert_eq!(
        store.events_after(0, 10)?,
        [event.clone(), attached.clone()]
    );
    assert_eq!(store.search("project", "שלום", 10)?, std::slice::from_ref(&event));
    assert_eq!(store.read_payload(&attached.payload)?, blob);
    assert_eq!(
        &Hash::from(Sha256::digest(&fs::read(
            root.path().join("attachments").join(cas::name(&hash))
        )?)),
        &hash
    );
    drop(store);

    let forged = Store::migrate_checked(root.path(), |db| {
        db.execute_batch(
            "DROP TRIGGER journal_no_update;
             UPDATE journal SET kind='forged' WHERE seq=1;",
        )?;
        Ok(())
    });
    let forged = forged.err().expect("corrupt staging must not publish");
    println!("Rejected (corrupt migration): {forged}");
    let store = Store::open(root.path())?;
    assert_eq!(store.format_version()?, FORMAT_V1);
    assert_eq!(store.audit_verify()?, 2);
    assert_eq!(store.search("project", "שָׁלוֹם", 10)?, [event]);
    assert_eq!(store.read_payload(&Payload::Attachment(hash))?, blob);
    assert_eq!(
        store
            .state("project", EntityType::Step, "leaf")?
            .unwrap()
            .kind,
        "step.done"
    );
    drop(store);

    let migrated = Store::migrate(root.path())?;
    assert_eq!(migrated.format_version()?, FORMAT_VERSION);
    assert_eq!(migrated.audit_verify()?, 2);
    assert_eq!(
        migrated.db.query_row(
            "SELECT version FROM store_format WHERE singleton=1",
            [],
            |row| { row.get::<_, i64>(0) }
        )?,
        i64::from(FORMAT_VERSION)
    );
    assert_eq!(migrated.search("project", "עולם", 10)?.len(), 1);
    assert_eq!(migrated.read_payload(&Payload::Attachment(hash))?, blob);
    assert!(!root.path().join("journal.sqlite3.prior").exists());
    drop(migrated);

    let mut checks = 0;
    let again = Store::migrate_checked(root.path(), |_| {
        checks += 1;
        Err(Error::Invalid("already migrated"))
    })?;
    assert_eq!(
        checks, 0,
        "a current root must not re-run the migration check"
    );
    assert_eq!(again.format_version()?, FORMAT_VERSION);
    assert_eq!(again.audit_verify()?, 2);
    assert_eq!(again.read_payload(&Payload::Attachment(hash))?, blob);
    drop(again);
    // Crash window: the live file was renamed aside and the new file was not
    // published. Opening the root must put the prior file back.
    fs::rename(
        root.path().join("journal.sqlite3"),
        root.path().join("journal.sqlite3.prior"),
    )?;
    let recovered = Store::open(root.path())?;
    assert!(!root.path().join("journal.sqlite3.prior").exists());
    assert_eq!(recovered.format_version()?, FORMAT_VERSION);
    assert_eq!(recovered.audit_verify()?, 2);
    assert_eq!(recovered.read_payload(&Payload::Attachment(hash))?, blob);
    println!(
        "Format {} after rollback stayed usable; format {} verified and idempotent",
        FORMAT_V1, FORMAT_VERSION
    );
    Ok(())
}
