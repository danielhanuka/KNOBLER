//! Quarantined reader. It labels bytes. It does not fetch, write, or run anything.

use std::collections::BTreeSet;

use crate::Capability;

use super::tag::{Origin, TaggedValue, sanitize_target};

/// Where the daemon already obtained bytes. The body is not an instruction to
/// read somewhere else; a page that names another URL does not create a fetch.
pub enum Source<'a> {
    WebPage { url: &'a str, body: &'a [u8] },
    Readme { path: &'a str, body: &'a [u8] },
    File { path: &'a str, body: &'a [u8] },
    ToolOutput { tool: &'a str, body: &'a [u8] },
    Issue { id: &'a str, body: &'a [u8] },
}

/// Reads untrusted content into a tagged value.
///
/// The capability set is always empty: no write, shell, network, git or
/// credential capability. The fetch that produced a web page, if any, already
/// happened before `read` and cannot be repeated or redirected by the body.
#[derive(Clone, Copy, Debug, Default)]
pub struct Quarantine;

impl Quarantine {
    pub fn new() -> Self {
        Self
    }

    pub fn capabilities(&self) -> BTreeSet<Capability> {
        BTreeSet::new()
    }

    /// Copy `source`'s body and attach the channel's provenance. The body is
    /// not rewritten, so an injection string stays intact and still tainted.
    pub fn read(&self, source: Source<'_>) -> TaggedValue {
        let (origin, body) = match source {
            Source::WebPage { url, body } => (
                Origin::WebPage {
                    url: sanitize_target(url),
                },
                body,
            ),
            Source::Readme { path, body } => (
                Origin::Readme {
                    path: sanitize_target(path),
                },
                body,
            ),
            Source::File { path, body } => (
                Origin::File {
                    path: sanitize_target(path),
                },
                body,
            ),
            Source::ToolOutput { tool, body } => (
                Origin::ToolOutput {
                    tool: sanitize_target(tool),
                },
                body,
            ),
            Source::Issue { id, body } => (
                Origin::Issue {
                    id: sanitize_target(id),
                },
                body,
            ),
        };
        TaggedValue::from_origin(origin, body.to_vec())
    }
}
