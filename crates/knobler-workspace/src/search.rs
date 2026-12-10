//! Find-in-project: literal substring search over text files.

use std::{fs, io::Read, path::Path};

use crate::{Error, Result, skipped_dir};

const MAX_FILE: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub path: String,
    /// 1-based line.
    pub line: usize,
    /// 0-based UTF-8 byte-free character column of the match start.
    pub column: usize,
    pub text: String,
}

pub struct Options {
    pub case_sensitive: bool,
    pub max_hits: usize,
}

pub fn search(root: &Path, query: &str, options: &Options) -> Result<(Vec<Hit>, bool)> {
    if query.is_empty() {
        return Err(Error::Invalid("empty query".into()));
    }
    let needle = if options.case_sensitive {
        query.to_owned()
    } else {
        query.to_lowercase()
    };
    let mut hits = Vec::new();
    let mut truncated = false;
    walk(root, root, &needle, options, &mut hits, &mut truncated);
    Ok((hits, truncated))
}

fn walk(
    root: &Path,
    dir: &Path,
    needle: &str,
    o: &Options,
    hits: &mut Vec<Hit>,
    truncated: &mut bool,
) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut items: Vec<_> = read.flatten().collect();
    items.sort_by_key(|item| item.file_name());
    for item in items {
        if *truncated {
            return;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let Ok(meta) = fs::symlink_metadata(item.path()) else {
            continue;
        };
        if meta.is_dir() {
            if !skipped_dir(&name) {
                walk(root, &item.path(), needle, o, hits, truncated);
            }
        } else if meta.is_file() && meta.len() <= MAX_FILE {
            scan_file(root, &item.path(), needle, o, hits, truncated);
        }
    }
}

fn scan_file(
    root: &Path,
    path: &Path,
    needle: &str,
    o: &Options,
    hits: &mut Vec<Hit>,
    truncated: &mut bool,
) {
    let Ok(mut file) = fs::File::open(path) else {
        return;
    };
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() || bytes[..bytes.len().min(8192)].contains(&0) {
        return;
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return;
    };
    let rel = path
        .strip_prefix(root)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    for (index, line) in text.lines().enumerate() {
        let folded;
        let hay = if o.case_sensitive {
            line
        } else {
            folded = line.to_lowercase();
            &folded
        };
        if let Some(at) = hay.find(needle) {
            if hits.len() >= o.max_hits {
                *truncated = true;
                return;
            }
            // Column counts characters of the original line.
            let column = hay[..at].chars().count();
            hits.push(Hit {
                path: rel.clone(),
                line: index + 1,
                column,
                text: line.chars().take(300).collect(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_text_and_skips_binary_and_target() {
        let dir = std::env::temp_dir().join(format!("kw-search-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("target")).unwrap();
        fs::write(dir.join("a.rs"), "fn main() {}\nlet Needle = 1;\n").unwrap();
        fs::write(dir.join("target/x.rs"), "needle").unwrap();
        fs::write(dir.join("bin"), b"needle\0\0").unwrap();
        let (hits, _) = search(
            &dir,
            "needle",
            &Options {
                case_sensitive: false,
                max_hits: 10,
            },
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (hits[0].path.as_str(), hits[0].line, hits[0].column),
            ("a.rs", 2, 4)
        );
        let (none, _) = search(
            &dir,
            "needle",
            &Options {
                case_sensitive: true,
                max_hits: 10,
            },
        )
        .unwrap();
        assert!(none.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
