//! Duplicate unification, dead-code removal and dependency watch.
//!
//! All three are pure functions of the snapshot the caller already has.
//! Dependency watch applies deterministic filters (license allow-list, exact
//! advisory match, major-version change) and treats an unchanged etag plus
//! an unchanged pin list as a conditional not-modified response. No network
//! and no model call.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use super::types::{FeedSnapshot, PackagePin, SourceFile, hex};

const SIMILARITY_THRESHOLD: u32 = 80;

const ALLOWED_LICENSES: &[&str] = &[
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSD-2",
    "BSD-3",
    "ISC",
    "Apache-2.0",
    "CC0-1.0",
    "CC0",
    "Zlib",
];

#[derive(Clone, Debug, Eq, PartialEq)]
struct Function {
    name: String,
    body: String,
    /// First line of the item, including its doc comments.
    start: usize,
    /// One past the line of the closing brace.
    end: usize,
    /// A private, unattributed, top-level `fn` that owns its lines.
    removable: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalysisFinding {
    pub dedup_key: String,
    pub summary: String,
    pub artifact_path: String,
    pub note: String,
    /// Suggested new content of one file.
    pub suggested: Option<(String, String)>,
}

pub fn duplicate_findings(sources: &[SourceFile]) -> Vec<AnalysisFinding> {
    let mut functions = Vec::new();
    for source in sources {
        for function in parse_functions(&source.content) {
            if !function.body.is_empty() {
                functions.push((source.path.clone(), function));
            }
        }
    }
    let mut parent: Vec<usize> = (0..functions.len()).collect();
    fn find(parent: &mut [usize], index: usize) -> usize {
        if parent[index] != index {
            parent[index] = find(parent, parent[index]);
        }
        parent[index]
    }
    for left in 0..functions.len() {
        for right in (left + 1)..functions.len() {
            if functions[left].1.name == functions[right].1.name
                && functions[left].0 == functions[right].0
            {
                continue;
            }
            if similarity(&functions[left].1.body, &functions[right].1.body) >= SIMILARITY_THRESHOLD
            {
                let left_root = find(&mut parent, left);
                let right_root = find(&mut parent, right);
                if left_root != right_root {
                    parent[right_root] = left_root;
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for index in 0..functions.len() {
        groups
            .entry(find(&mut parent, index))
            .or_default()
            .push(index);
    }
    let mut findings = Vec::new();
    for members in groups.values() {
        if members.len() < 2 {
            continue;
        }
        let mut named: Vec<(String, String, String)> = members
            .iter()
            .map(|index| {
                (
                    functions[*index].1.name.clone(),
                    functions[*index].0.clone(),
                    functions[*index].1.body.clone(),
                )
            })
            .collect();
        named.sort();
        named.dedup();
        if named.len() < 2 {
            continue;
        }
        let keeper = named[0].0.clone();
        let keeper_body = named[0].2.clone();
        let mut artifact = String::from("routine: duplicate_unification\n");
        artifact.push_str(&format!("keeper: {keeper}\n"));
        artifact.push_str("similar:\n");
        for (name, path, body) in &named {
            let percent = similarity(body, &keeper_body);
            artifact.push_str(&format!("- {path} fn {name} similarity {percent}\n"));
        }
        artifact.push_str("action: keep the keeper and fold the others into it\n");
        let key_body = named
            .iter()
            .map(|(name, path, _)| format!("{path}:{name}"))
            .collect::<Vec<_>>()
            .join(",");
        findings.push(AnalysisFinding {
            dedup_key: format!("dup:{key_body}"),
            summary: format!(
                "similar functions {}",
                named
                    .iter()
                    .map(|(name, _, _)| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            artifact_path: named
                .iter()
                .map(|(_, path, _)| path.as_str())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", "),
            note: artifact,
            suggested: None,
        });
    }
    findings.sort_by(|left, right| left.dedup_key.cmp(&right.dedup_key));
    findings
}

/// One finding per file: private top-level functions that no analyzed source
/// mentions outside their own definition. Deliberately conservative: a mention
/// in a comment or string keeps the function.
pub fn dead_code_findings(sources: &[SourceFile]) -> Vec<AnalysisFinding> {
    let mut findings = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        if !source.path.ends_with(".rs") {
            continue;
        }
        let lines: Vec<&str> = source.content.split_inclusive('\n').collect();
        let dead: Vec<Function> = parse_functions(&source.content)
            .into_iter()
            .filter(|function| function.removable && function.name != "main")
            .filter(|function| {
                !sources.iter().enumerate().any(|(other, file)| {
                    file.content.lines().enumerate().any(|(number, line)| {
                        let own =
                            other == index && number >= function.start && number < function.end;
                        !own && identifiers(line).any(|word| word == function.name)
                    })
                })
            })
            .collect();
        if dead.is_empty() {
            continue;
        }
        let kept: String = lines
            .iter()
            .enumerate()
            .filter(|(number, _)| {
                !dead
                    .iter()
                    .any(|function| *number >= function.start && *number < function.end)
            })
            .map(|(_, line)| *line)
            .collect();
        let names = dead
            .iter()
            .map(|function| function.name.as_str())
            .collect::<Vec<_>>()
            .join(",");
        findings.push(AnalysisFinding {
            dedup_key: format!("dead:{}:{names}", source.path),
            summary: format!("unreferenced functions {names} in {}", source.path),
            artifact_path: source.path.clone(),
            note: format!(
                "routine: dead_code\nfile: {}\nremove: {names}\n",
                source.path
            ),
            suggested: Some((source.path.clone(), kept)),
        });
    }
    findings.sort_by(|left, right| left.dedup_key.cmp(&right.dedup_key));
    findings
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchCursor {
    pub etag: Option<String>,
    pub local_digest: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WatchOutcome {
    NotModified,
    Evaluated {
        findings: Vec<AnalysisFinding>,
        cursor: WatchCursor,
    },
}

pub fn dependency_watch(
    pins: &[PackagePin],
    previous: &[PackagePin],
    feed: Option<&FeedSnapshot>,
    seen: Option<&WatchCursor>,
) -> Result<WatchOutcome, String> {
    if let Some(feed) = feed {
        if feed.etag.trim().is_empty() || feed.etag.chars().any(|ch| ch.is_control()) {
            return Err("feed etag must be a non-empty single line".into());
        }
    }
    let local_digest = local_digest(pins, previous);
    let etag = feed.map(|item| item.etag.clone());
    if let Some(seen) = seen {
        if seen.local_digest == local_digest && seen.etag == etag {
            return Ok(WatchOutcome::NotModified);
        }
    }
    let mut findings = Vec::new();
    let mut previous_by_name: BTreeMap<&str, &PackagePin> = BTreeMap::new();
    for pin in previous {
        previous_by_name.insert(pin.name.as_str(), pin);
    }
    for pin in pins {
        if !license_allowed(&pin.license) {
            findings.push(dep_finding(
                "license",
                &pin.name,
                &pin.version,
                &format!("license {} is outside the allow-list", pin.license),
                &format!("license:{}", pin.license),
            ));
        }
        if let Some(prior) = previous_by_name.get(pin.name.as_str()) {
            if let (Some(before), Some(after)) = (major(&prior.version), major(&pin.version)) {
                if after > before {
                    findings.push(dep_finding(
                        "breaking",
                        &pin.name,
                        &pin.version,
                        &format!(
                            "major version changed from {} to {}",
                            prior.version, pin.version
                        ),
                        &format!("breaking:{}:{}", prior.version, pin.version),
                    ));
                }
            }
        }
        if let Some(feed) = feed {
            for advisory in &feed.advisories {
                if advisory.package == pin.name && advisory.affected == pin.version {
                    findings.push(dep_finding(
                        "advisory",
                        &pin.name,
                        &pin.version,
                        &format!(
                            "advisory {} affects {}, fixed in {}",
                            advisory.id, advisory.affected, advisory.fixed
                        ),
                        &format!("advisory:{}", advisory.id),
                    ));
                }
            }
        }
    }
    findings.sort_by(|left, right| left.dedup_key.cmp(&right.dedup_key));
    findings.dedup_by(|left, right| left.dedup_key == right.dedup_key);
    Ok(WatchOutcome::Evaluated {
        findings,
        cursor: WatchCursor { etag, local_digest },
    })
}

pub fn license_allowed(license: &str) -> bool {
    ALLOWED_LICENSES.contains(&license)
}

fn dep_finding(
    kind: &str,
    package: &str,
    version: &str,
    detail: &str,
    suffix: &str,
) -> AnalysisFinding {
    let note = format!(
        "routine: dependency_watch\npackage: {package}\nkind: {kind}\nversion: {version}\ndetail: {detail}\n"
    );
    AnalysisFinding {
        dedup_key: format!("dep:{package}:{suffix}"),
        summary: format!("{package} {detail}"),
        artifact_path: format!("{package} {version}"),
        note,
        suggested: None,
    }
}

fn local_digest(pins: &[PackagePin], previous: &[PackagePin]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"KNOBLER dependency watch v1\0");
    hash_pins(&mut hasher, pins);
    hash_pins(&mut hasher, previous);
    format!("sha256:{}", hex(&hasher.finalize()))
}

fn hash_pins(hasher: &mut Sha256, pins: &[PackagePin]) {
    let mut ordered: Vec<&PackagePin> = pins.iter().collect();
    ordered.sort_by(|left, right| {
        (&left.name, &left.version, &left.license).cmp(&(
            &right.name,
            &right.version,
            &right.license,
        ))
    });
    hasher.update((ordered.len() as u64).to_be_bytes());
    for pin in ordered {
        for part in [&pin.name, &pin.version, &pin.license] {
            hasher.update((part.len() as u64).to_be_bytes());
            hasher.update(part.as_bytes());
        }
    }
}

fn major(version: &str) -> Option<u64> {
    let head = version.split(['.', '-', '+']).next().unwrap_or("");
    if head.is_empty() || !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    head.parse().ok()
}

/// The source with comments and the contents of string and character literals
/// blanked, so braces and keywords can be counted. Same length, same lines.
fn code_only(source: &str) -> Vec<u8> {
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut blank = |from: usize, to: usize| {
        for byte in &mut out[from..to.min(bytes.len())] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    let at = |index: usize| bytes.get(index).copied().unwrap_or(0);
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        let boundary = index == 0 || !is_ident_byte(bytes[index - 1]);
        let raw_prefix = match (at(index), at(index + 1)) {
            (b'r', _) => Some(1),
            (b'b' | b'c', b'r') => Some(2),
            _ => None,
        };
        let raw = raw_prefix.filter(|_| boundary).and_then(|prefix| {
            let mut hashes = 0;
            while at(index + prefix + hashes) == b'#' {
                hashes += 1;
            }
            (at(index + prefix + hashes) == b'"').then_some((prefix + hashes + 1, hashes))
        });
        if at(index) == b'/' && at(index + 1) == b'/' {
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            blank(start, index);
        } else if at(index) == b'/' && at(index + 1) == b'*' {
            let mut depth = 0;
            while index < bytes.len() {
                if at(index) == b'/' && at(index + 1) == b'*' {
                    depth += 1;
                    index += 2;
                } else if at(index) == b'*' && at(index + 1) == b'/' {
                    depth -= 1;
                    index += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    index += 1;
                }
            }
            blank(start, index);
        } else if let Some((open, hashes)) = raw {
            index += open;
            while index < bytes.len()
                && !(bytes[index] == b'"' && (1..=hashes).all(|n| at(index + n) == b'#'))
            {
                index += 1;
            }
            index += 1 + hashes;
            blank(start, index);
        } else if at(index) == b'"' {
            index += 1;
            while index < bytes.len() && bytes[index] != b'"' {
                index += if bytes[index] == b'\\' { 2 } else { 1 };
            }
            index += 1;
            blank(start, index);
        } else if at(index) == b'\'' {
            // A character literal closes within one char; a lifetime does not.
            let end = if at(index + 1) == b'\\' {
                (index + 3..bytes.len()).find(|n| bytes[*n] == b'\'')
            } else {
                source
                    .get(index + 1..)
                    .and_then(|rest| rest.chars().next())
                    .map(|ch| index + 1 + ch.len_utf8())
                    .filter(|n| at(*n) == b'\'')
            };
            match end {
                Some(end) => {
                    index = end + 1;
                    blank(start, index);
                }
                None => index += 1,
            }
        } else {
            index += 1;
        }
    }
    out
}

/// Functions with a body. Returns nothing when the braces do not balance.
fn parse_functions(source: &str) -> Vec<Function> {
    let code = code_only(source);
    let lines: Vec<&str> = source.lines().collect();
    let line_of = |index: usize| code[..index].iter().filter(|b| **b == b'\n').count();
    let mut depth_at = Vec::with_capacity(code.len());
    let mut depth = 0i64;
    for byte in &code {
        depth_at.push(depth);
        match byte {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return Vec::new();
        }
    }
    if depth != 0 {
        return Vec::new();
    }
    let mut functions = Vec::new();
    for at in 0..code.len() {
        if !code[at..].starts_with(b"fn ") || (at > 0 && is_ident_byte(code[at - 1])) {
            continue;
        }
        let name: String = code[at + 3..]
            .iter()
            .skip_while(|b| **b == b' ')
            .take_while(|b| is_ident_byte(**b))
            .map(|b| char::from(*b))
            .collect();
        if name.is_empty() {
            continue;
        }
        let mut after_name = at + 3;
        while after_name < code.len() && code[after_name] == b' ' {
            after_name += 1;
        }
        while after_name < code.len() && is_ident_byte(code[after_name]) {
            after_name += 1;
        }
        // The body brace is the `{` after the parameter list. Braces inside
        // `<...>` (const generics) are not the body, and a `{` before `()` is
        // not one either. Declarations that end in `;` have no body.
        let Some(open) = find_body_brace(&code, after_name) else {
            continue;
        };
        let Some(close) = (open + 1..code.len())
            .find(|index| code[*index] == b'}' && depth_at[*index] == depth_at[open] + 1)
        else {
            continue;
        };
        let first = line_of(at);
        let mut start = first;
        while start > 0 && lines[start - 1].trim_start().starts_with("///") {
            start -= 1;
        }
        let attributed = lines[..start]
            .iter()
            .rev()
            .map(|line| line.trim())
            .find(|line| !line.is_empty() && !line.starts_with("//"))
            .is_some_and(|line| line.starts_with("#[") || line.ends_with(']'));
        let column_zero = at == 0 || code[at - 1] == b'\n';
        let owns_tail = code[close + 1..]
            .iter()
            .take_while(|b| **b != b'\n')
            .all(u8::is_ascii_whitespace);
        // A qualifier on the previous line (`pub`, `pub(crate)`, `async`, …)
        // means this `fn` is not a standalone item. Only an item boundary
        // (start of file, or a line ending `;` or `}`) may precede a removal.
        let boundary = item_boundary(&lines, start);
        functions.push(Function {
            name,
            body: normalize_body(source.get(open + 1..close).unwrap_or("")),
            start,
            end: line_of(close) + 1,
            removable: depth_at[at] == 0 && column_zero && !attributed && owns_tail && boundary,
        });
    }
    functions
}

/// `{` that opens the function body, starting just after the function name.
fn find_body_brace(code: &[u8], mut index: usize) -> Option<usize> {
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut angle = 0i32;
    let mut params_closed = false;
    while index < code.len() {
        match code[index] {
            b'(' if angle == 0 && bracket == 0 => paren += 1,
            b')' if angle == 0 && bracket == 0 && paren > 0 => {
                paren -= 1;
                if paren == 0 {
                    params_closed = true;
                }
            }
            b'[' if paren == 0 && angle == 0 => bracket += 1,
            b']' if paren == 0 && angle == 0 && bracket > 0 => bracket -= 1,
            b'<' if paren == 0 && bracket == 0 => angle += 1,
            b'>' if paren == 0 && bracket == 0 && angle > 0 => angle -= 1,
            b'{' if paren == 0 && bracket == 0 && angle == 0 && params_closed => {
                return Some(index);
            }
            b';' if paren == 0 && bracket == 0 && angle == 0 => return None,
            _ => {}
        }
        index += 1;
    }
    None
}

/// True when `fn` at `start` begins a new item, not a wrapped qualifier.
fn item_boundary(lines: &[&str], start: usize) -> bool {
    lines[..start]
        .iter()
        .rev()
        .map(|line| line.trim())
        .find(|line| !line.is_empty() && !line.starts_with("//"))
        .is_none_or(|line| line.ends_with(';') || line.ends_with('}'))
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn identifiers(line: &str) -> impl Iterator<Item = &str> {
    line.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .filter(|word| !word.is_empty())
}

fn normalize_body(body: &str) -> String {
    let mut out = String::new();
    for line in body.lines() {
        let code = line.split("//").next().unwrap_or("");
        let collapsed = code.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&collapsed);
    }
    out
}

fn tokens(body: &str) -> BTreeSet<String> {
    identifiers(body).map(str::to_ascii_lowercase).collect()
}

fn similarity(left: &str, right: &str) -> u32 {
    let left = tokens(left);
    let right = tokens(right);
    let union = left.union(&right).count();
    if union == 0 {
        return 100;
    }
    let intersection = left.intersection(&right).count();
    u32::try_from(intersection * 100 / union).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::super::types::Advisory;
    use super::*;

    fn source(path: &str, content: &str) -> SourceFile {
        SourceFile {
            path: path.into(),
            content: content.into(),
        }
    }

    #[test]
    fn slightly_divergent_functions_unify_and_unrelated_functions_do_not() {
        let card = "fn render_card() {\n  let title = title();\n  let body = body();\n  let footer = footer();\n  let action = action();\n  layout(title, body, footer, action)\n}\n";
        let panel = "fn render_panel() {\n  let title = title();\n  let body = body();\n  let footer = footer();\n  let action = action_alt();\n  layout(title, body, footer, action)\n}\n";
        let other = "fn hash_pin() {\n  sha256(pin)\n}\n";
        let text = format!("{card}{panel}{other}");
        let card_fn = parse_functions(card);
        let panel_fn = parse_functions(panel);
        let other_fn = parse_functions(other);
        let pair = similarity(&card_fn[0].body, &panel_fn[0].body);
        let far = similarity(&card_fn[0].body, &other_fn[0].body);
        assert!(pair >= SIMILARITY_THRESHOLD, "pair similarity {pair}");
        assert!(far < SIMILARITY_THRESHOLD, "unrelated similarity {far}");
        let findings = duplicate_findings(&[source("src/ui.rs", &text)]);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].note.contains("render_card"));
        assert!(findings[0].note.contains("render_panel"));
        assert!(!findings[0].note.contains("hash_pin"));
    }

    #[test]
    fn uncalled_function_is_removed_and_main_is_kept() {
        let text = "\
fn main() {
  used()
}

fn used() {
  let value = 1;
  value
}

fn unused_helper() {
  let value = 2;
  value
}
";
        let findings = dead_code_findings(&[source("src/app.rs", text)]);
        assert_eq!(findings.len(), 1);
        let kept = &findings[0].suggested.as_ref().expect("content").1;
        assert!(kept.contains("fn main()"));
        assert!(kept.contains("fn used()"));
        assert!(!kept.contains("fn unused_helper()"));
    }

    #[test]
    fn removal_never_takes_public_attributed_referenced_or_nested_code() {
        let text = r#"fn main() {
  public_api();
  let items = [1].map(by_value);
}
/// Gone with its function.
fn dead_one() {
  let brace = "}";
  let ch = '{';
}
pub fn public_api() {
  2
}
pub(crate) async fn crate_api() {}
#[no_mangle]
fn exported() {}
fn by_value(x: u8) -> u8 { x }
struct S;
impl S {
  fn method(&self) {}
}
"#;
        let findings = dead_code_findings(&[source("src/a.rs", text)]);
        let kept = &findings[0].suggested.as_ref().expect("content").1;
        assert_eq!(findings[0].dedup_key, "dead:src/a.rs:dead_one");
        let removed = "/// Gone with its function.\nfn dead_one() {\n  let brace = \"}\";\n  let ch = '{';\n}\n";
        assert_eq!(*kept, text.replace(removed, ""));
        assert!(dead_code_findings(&[source("src/b.rs", "fn broken() {\n")]).is_empty());
    }

    #[test]
    fn removal_keeps_wrapped_visibility_and_const_generic_bodies() {
        let text = "\
fn main() {
  live()
  generic::<1>()
}
pub(crate)
fn live() {
  1
}
async
fn also_live() {
  2
}
fn generic<const N: usize = { 1 }>() {
  live()
}
fn dead_split() {
  3
}
";
        let findings = dead_code_findings(&[source("src/a.rs", text)]);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].dedup_key, "dead:src/a.rs:dead_split");
        let kept = &findings[0].suggested.as_ref().expect("content").1;
        assert!(kept.contains("pub(crate)\nfn live()"));
        assert!(kept.contains("async\nfn also_live()"));
        assert!(kept.contains("fn generic<const N: usize = { 1 }>()"));
        assert!(kept.contains("live()"));
        assert!(!kept.contains("fn dead_split()"));
    }

    #[test]
    fn unchanged_etag_and_pins_are_not_modified() {
        let previous = vec![PackagePin {
            name: "chrono".into(),
            version: "0.4.38".into(),
            license: "MIT".into(),
        }];
        let pins = vec![PackagePin {
            name: "chrono".into(),
            version: "1.0.0".into(),
            license: "MIT".into(),
        }];
        let feed = FeedSnapshot {
            etag: "etag-1".into(),
            advisories: vec![Advisory {
                id: "ADV-1".into(),
                package: "chrono".into(),
                affected: "1.0.0".into(),
                fixed: "1.0.1".into(),
                summary: "clock panic".into(),
            }],
        };
        let first = dependency_watch(&pins, &previous, Some(&feed), None).expect("watch");
        let WatchOutcome::Evaluated { findings, cursor } = first else {
            panic!("first observation must evaluate");
        };
        assert!(
            findings
                .iter()
                .any(|item| item.dedup_key.contains("advisory"))
        );
        assert!(
            findings
                .iter()
                .any(|item| item.dedup_key.contains("breaking"))
        );
        let second = dependency_watch(&pins, &previous, Some(&feed), Some(&cursor)).expect("304");
        assert_eq!(second, WatchOutcome::NotModified);
    }
}
