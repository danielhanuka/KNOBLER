//! Line-based symbol extraction for the common languages of a repository.
//!
//! This is a ranking aid, not a parser: it finds declarations at the start
//! of a line and estimates each symbol's span as running to the line before
//! the next declaration at the same or a lower indentation.

/// A declaration found in a file. Lines are 1-based and inclusive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub line: u32,
    pub end: u32,
}

fn ident_prefix(s: &str) -> &str {
    let end = s
        .char_indices()
        .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
        .map_or(s.len(), |(i, _)| i);
    &s[..end]
}

fn strip_any<'a>(mut s: &'a str, prefixes: &[&str]) -> &'a str {
    loop {
        let before = s;
        for p in prefixes {
            if let Some(rest) = s.strip_prefix(p) {
                s = rest.trim_start();
            }
        }
        if s.starts_with("pub(") {
            if let Some(close) = s.find(')') {
                s = s[close + 1..].trim_start();
            }
        }
        if s.starts_with('@') {
            // Swift / TypeScript attributes and decorators on the same line.
            match s.find(char::is_whitespace) {
                Some(sp) => s = s[sp..].trim_start(),
                None => return "",
            }
        }
        if s == before {
            return s;
        }
    }
}

fn keyword<'a>(s: &'a str, table: &[(&str, &'static str)]) -> Option<(&'static str, &'a str)> {
    table
        .iter()
        .find_map(|(kw, kind)| s.strip_prefix(kw).map(|rest| (*kind, rest.trim_start())))
}

fn rust(line: &str) -> Option<(String, String)> {
    let s = strip_any(line, &["pub ", "async ", "unsafe ", "default ", "extern \"C\" "]);
    if let Some(rest) = s.strip_prefix("const fn ").or_else(|| s.strip_prefix("const unsafe fn ")) {
        let name = ident_prefix(rest.trim_start());
        return (!name.is_empty()).then(|| (name.into(), "fn".into()));
    }
    if let Some(rest) = s.strip_prefix("impl") {
        if !(rest.starts_with(' ') || rest.starts_with('<')) {
            return None;
        }
        let mut rest = rest.trim_start();
        if rest.starts_with('<') {
            let mut depth = 0i32;
            let mut cut = rest.len();
            for (i, c) in rest.char_indices() {
                match c {
                    '<' => depth += 1,
                    '>' => {
                        depth -= 1;
                        if depth == 0 {
                            cut = i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            rest = rest[cut..].trim_start();
        }
        let target = rest.rsplit(" for ").next().unwrap_or(rest).trim_start();
        let target = target.trim_start_matches(['&', '\'']).trim_start();
        let last = target.split("::").last().unwrap_or(target);
        let name = ident_prefix(last);
        return (!name.is_empty()).then(|| (name.into(), "impl".into()));
    }
    let (kind, rest) = keyword(
        s,
        &[
            ("fn ", "fn"),
            ("struct ", "struct"),
            ("enum ", "enum"),
            ("trait ", "trait"),
            ("mod ", "mod"),
            ("type ", "type"),
            ("const ", "const"),
            ("static ", "static"),
            ("union ", "union"),
            ("macro_rules! ", "macro"),
        ],
    )?;
    let name = ident_prefix(rest.trim_start_matches("mut "));
    (!name.is_empty() && name != "_").then(|| (name.into(), kind.into()))
}

fn python(line: &str) -> Option<(String, String)> {
    let s = strip_any(line, &["async "]);
    let (kind, rest) = keyword(s, &[("def ", "def"), ("class ", "class")])?;
    let name = ident_prefix(rest);
    (!name.is_empty()).then(|| (name.into(), kind.into()))
}

fn swift(line: &str) -> Option<(String, String)> {
    let s = strip_any(
        line,
        &[
            "public ", "private ", "internal ", "fileprivate ", "open ", "final ", "static ",
            "override ", "nonisolated ", "mutating ", "indirect ", "required ", "convenience ",
            "private(set) ", "public(set) ",
        ],
    );
    let (kind, rest) = keyword(
        s,
        &[
            ("func ", "func"),
            ("class ", "class"),
            ("struct ", "struct"),
            ("enum ", "enum"),
            ("protocol ", "protocol"),
            ("extension ", "extension"),
            ("actor ", "actor"),
        ],
    )?;
    let name = ident_prefix(rest);
    (!name.is_empty()).then(|| (name.into(), kind.into()))
}

fn script(line: &str, top_level: bool) -> Option<(String, String)> {
    let s = strip_any(line, &["export ", "default ", "async ", "declare ", "abstract "]);
    if let Some((kind, rest)) = keyword(
        s,
        &[
            ("function* ", "function"),
            ("function ", "function"),
            ("class ", "class"),
            ("interface ", "interface"),
            ("type ", "type"),
            ("enum ", "enum"),
        ],
    ) {
        let name = ident_prefix(rest);
        return (!name.is_empty()).then(|| (name.into(), kind.into()));
    }
    if top_level {
        let (_, rest) = keyword(s, &[("const ", "const"), ("let ", "let")])?;
        let name = ident_prefix(rest);
        let after = rest[name.len()..].trim_start();
        if !name.is_empty() && (after.starts_with('=') || after.starts_with(':')) {
            return Some((name.into(), "const".into()));
        }
    }
    None
}

fn go(line: &str) -> Option<(String, String)> {
    if let Some(rest) = line.strip_prefix("func ") {
        let rest = if rest.starts_with('(') {
            rest.find(')').map_or("", |i| rest[i + 1..].trim_start())
        } else {
            rest
        };
        let name = ident_prefix(rest);
        return (!name.is_empty()).then(|| (name.into(), "func".into()));
    }
    let rest = line.strip_prefix("type ")?;
    let name = ident_prefix(rest);
    (!name.is_empty()).then(|| (name.into(), "type".into()))
}

fn shell(line: &str) -> Option<(String, String)> {
    if let Some(rest) = line.strip_prefix("function ") {
        let name = ident_prefix(rest);
        return (!name.is_empty()).then(|| (name.into(), "function".into()));
    }
    let name = ident_prefix(line);
    let after = line[name.len()..].trim_start();
    (!name.is_empty() && after.starts_with("()")).then(|| (name.into(), "function".into()))
}

fn markdown(line: &str) -> Option<(String, String)> {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let title = line[hashes..].trim();
    (line[hashes..].starts_with(' ') && !title.is_empty()).then(|| (title.into(), "heading".into()))
}

/// Symbols of a file, chosen by its extension. Unknown types yield none.
pub fn extract(ext: &str, text: &str) -> Vec<Symbol> {
    let lang: fn(&str, bool) -> Option<(String, String)> = match ext {
        "rs" => |l, _| rust(l),
        "py" => |l, _| python(l),
        "swift" => |l, _| swift(l),
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => script,
        "go" => |l, _| go(l),
        "sh" | "bash" | "zsh" => |l, _| shell(l),
        "md" | "markdown" => |l, _| markdown(l),
        _ => return Vec::new(),
    };
    let mut found: Vec<(Symbol, usize)> = Vec::new();
    let mut total = 0u32;
    let mut in_fence = false;
    for (i, raw) in text.lines().enumerate() {
        total = u32::try_from(i + 1).unwrap_or(u32::MAX);
        let trimmed = raw.trim_start();
        let indent = raw.len() - trimmed.len();
        if ext == "md" || ext == "markdown" {
            if trimmed.starts_with("```") {
                in_fence = !in_fence;
            }
            if in_fence || indent > 0 {
                continue;
            }
        }
        if trimmed.starts_with("//") || (trimmed.starts_with('#') && ext != "md" && ext != "markdown") {
            continue;
        }
        if let Some((name, kind)) = lang(trimmed, indent == 0) {
            found.push((Symbol { name, kind, line: total, end: total }, indent));
        }
    }
    let n = found.len();
    for i in 0..n {
        let indent = found[i].1;
        let end = found[i + 1..]
            .iter()
            .find(|(_, other)| *other <= indent)
            .map_or(total, |(s, _)| s.line.saturating_sub(1));
        found[i].0.end = end.max(found[i].0.line);
    }
    found.into_iter().map(|(s, _)| s).collect()
}

#[cfg(test)]
mod tests {
    use super::extract;

    fn names(ext: &str, text: &str) -> Vec<(String, String, u32, u32)> {
        extract(ext, text)
            .into_iter()
            .map(|s| (s.name, s.kind, s.line, s.end))
            .collect()
    }

    #[test]
    fn rust_symbols() {
        let text = "use x;\npub struct Goal {\n    a: u8,\n}\nimpl<T: Clone> Display for Goal<T> {\n    pub fn parse(input: &str) -> Self {\n        todo!()\n    }\n    pub(crate) const fn size() -> u8 { 1 }\n}\n#[test]\nfn ok() {}\n";
        assert_eq!(
            names("rs", text),
            [
                ("Goal".into(), "struct".into(), 2, 4),
                ("Goal".into(), "impl".into(), 5, 11),
                ("parse".into(), "fn".into(), 6, 8),
                ("size".into(), "fn".into(), 9, 11),
                ("ok".into(), "fn".into(), 12, 12),
            ]
        );
    }

    #[test]
    fn other_languages() {
        assert_eq!(names("py", "class A:\n    def run(self):\n        pass\n")[1].0, "run");
        assert_eq!(names("swift", "@MainActor final class Store {\n}\n")[0].0, "Store");
        assert_eq!(names("ts", "export const render = () => 1;\n")[0].0, "render");
        assert_eq!(names("go", "func (s *S) Serve() {}\n")[0].0, "Serve");
        assert_eq!(names("md", "# כותרת\n```\n# not\n```\n")[0].0, "כותרת");
        assert!(names("toml", "[a]\n").is_empty());
    }
}
