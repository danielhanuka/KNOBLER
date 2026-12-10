//! What each adapter can be given and what it can enforce.
//!
//! One rule keeps these profiles honest: a feature is [`Support::Native`] only
//! when this compiler writes the native file that carries it. A CLI may offer
//! more than is listed here; until the compiler renders it, it is unsupported
//! and a constraint that needs it is flagged.

use std::collections::BTreeSet;

/// A thing a harness constraint needs from whoever runs the session.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Feature {
    ShellRule,
    ReadRule,
    EditRule,
    /// "Write only inside these paths."
    WriteScope,
    SubagentRule,
    HookPreTool,
    HookPostTool,
    HookSessionStart,
    HookStop,
    /// A rule or hook this compiler has no vocabulary for.
    Unknown,
}

impl Feature {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ShellRule => "shell-rule",
            Self::ReadRule => "read-rule",
            Self::EditRule => "edit-rule",
            Self::WriteScope => "write-scope",
            Self::SubagentRule => "subagent-rule",
            Self::HookPreTool => "hook-pre-tool",
            Self::HookPostTool => "hook-post-tool",
            Self::HookSessionStart => "hook-session-start",
            Self::HookStop => "hook-stop",
            Self::Unknown => "unknown",
        }
    }
}

/// How an adapter receives instructions, skills and rules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layout {
    Claude,
    OpenCode,
    Gemini,
    /// Reads `AGENTS.md` and a skills directory. No rule files are rendered.
    AgentsMd,
    /// No files are read. Everything travels in the prompt.
    Inline,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Target {
    pub id: String,
    pub layout: Layout,
    /// Workspace-relative skills directory. `None` inlines skills in the prompt.
    pub skills_dir: Option<&'static str>,
    native: BTreeSet<Feature>,
    /// Command-line flags that switch the CLI's own permission checks off.
    pub bypass_flags: Vec<String>,
}

/// Flags that make a CLI approve everything. Its permission rules cannot be
/// relied on when the launch command carries one.
const BYPASS: &[&str] = &[
    "--dangerously-skip-permissions",
    "--dangerously-bypass-approvals-and-sandbox",
    "--always-approve",
    "--auto",
    "--force",
    "--yolo",
];

impl Target {
    /// Profile for an adapter id (the ids of `adapters/*.json` and
    /// `tasks/executors.json`). `None` for an adapter with no profile.
    pub fn builtin(id: &str) -> Option<Self> {
        use Feature::{
            EditRule, HookPostTool, HookPreTool, HookSessionStart, HookStop, ReadRule, ShellRule,
            SubagentRule, WriteScope,
        };
        let (layout, skills_dir, native): (_, _, &[Feature]) = match id {
            "claude" => (
                Layout::Claude,
                Some(".claude/skills"),
                &[
                    ShellRule,
                    ReadRule,
                    EditRule,
                    SubagentRule,
                    HookPreTool,
                    HookPostTool,
                    HookSessionStart,
                    HookStop,
                ],
            ),
            "opencode" | "deepseek" => (
                Layout::OpenCode,
                Some(".agents/skills"),
                &[ShellRule, ReadRule, EditRule, WriteScope, SubagentRule],
            ),
            "gemini" => (Layout::Gemini, Some(".agents/skills"), &[]),
            "grok" => (Layout::AgentsMd, Some(".claude/skills"), &[]),
            "codex" | "cursor" | "agy" | "agy-claude" => (Layout::AgentsMd, Some(".agents/skills"), &[]),
            "ollama" => (Layout::Inline, None, &[]),
            _ => return None,
        };
        Some(Self {
            id: id.to_owned(),
            layout,
            skills_dir,
            native: native.iter().copied().collect(),
            bypass_flags: Vec::new(),
        })
    }

    pub fn supports(&self, feature: Feature) -> bool {
        self.native.contains(&feature)
    }

    /// Narrow the profile to how the adapter is actually launched. A bypass
    /// flag removes native support for every permission rule. Hooks stay.
    pub fn launched_with(mut self, argv: &[String]) -> Self {
        let mut found: Vec<String> = argv
            .iter()
            .filter(|arg| BYPASS.contains(&arg.as_str()))
            .cloned()
            .collect();
        if argv
            .windows(2)
            .any(|pair| pair[0] == "--approval-mode" && pair[1] == "yolo")
        {
            found.push("--approval-mode yolo".to_owned());
        }
        if !found.is_empty() {
            for feature in [
                Feature::ShellRule,
                Feature::ReadRule,
                Feature::EditRule,
                Feature::WriteScope,
                Feature::SubagentRule,
            ] {
                self.native.remove(&feature);
            }
        }
        self.bypass_flags = found;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_flag_removes_permission_support_only() {
        let argv = vec!["claude".to_owned(), "--dangerously-skip-permissions".into()];
        let target = Target::builtin("claude")
            .expect("claude")
            .launched_with(&argv);
        assert!(!target.supports(Feature::ShellRule));
        assert!(target.supports(Feature::HookPreTool));
        let yolo = vec!["--approval-mode".to_owned(), "yolo".into()];
        let gemini = Target::builtin("gemini")
            .expect("gemini")
            .launched_with(&yolo);
        assert_eq!(gemini.bypass_flags, ["--approval-mode yolo"]);
        assert!(Target::builtin("nobody").is_none());
    }
}
