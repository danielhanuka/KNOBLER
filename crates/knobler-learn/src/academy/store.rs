//! Local persistence: a line format, tab-separated, with escaped fields.
use super::Academy;
use super::lesson::Lesson;
use super::mastery::{MAX_BOX_IDX, State};

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn serialize(a: &Academy) -> String {
    let mut s = String::from("knobler-academy v1\n");
    s += &format!("enabled\t{}\n", a.enabled());
    for (id, st) in &a.mastery.states {
        s += &format!(
            "m\t{}\t{}\t{}\t{}\n",
            esc(id),
            st.score,
            st.box_idx,
            st.next_review
        );
    }
    for l in a.cache().values() {
        s += &format!(
            "l\t{}\t{}\t{}\t{}\t{}\t{}\n",
            esc(&l.event_id),
            esc(&l.concepts.join(",")),
            esc(&l.event_text),
            esc(&l.beginner),
            esc(&l.practical),
            esc(&l.advanced)
        );
    }
    s
}

pub fn deserialize(text: &str) -> Result<Academy, String> {
    let mut lines = text.lines();
    if lines.next() != Some("knobler-academy v1") {
        return Err("unknown academy file".into());
    }
    let mut a = Academy::new();
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["enabled", "true"] => *a.parts_mut().0 = true,
            ["enabled", "false"] => *a.parts_mut().0 = false,
            ["enabled", _] => return Err("bad enabled".into()),
            ["m", id, score, bx, next] => {
                let box_idx: usize = bx.parse().map_err(|_| "bad box")?;
                if box_idx > MAX_BOX_IDX {
                    return Err("bad box".into());
                }
                let st = State {
                    score: score.parse().map_err(|_| "bad score")?,
                    box_idx,
                    next_review: next.parse().map_err(|_| "bad time")?,
                };
                a.mastery.states.insert(unesc(id), st);
            }
            ["l", id, cs, raw, b, p, adv] => {
                let id = unesc(id);
                let concepts = unesc(cs)
                    .split(',')
                    .filter(|x| !x.is_empty())
                    .map(String::from)
                    .collect();
                a.parts_mut().1.insert(
                    id.clone(),
                    Lesson {
                        event_id: id,
                        event_text: unesc(raw),
                        concepts,
                        beginner: unesc(b),
                        practical: unesc(p),
                        advanced: unesc(adv),
                    },
                );
            }
            [""] => {}
            _ => return Err(format!("bad line: {line}")),
        }
    }
    Ok(a)
}
