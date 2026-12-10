//! Fail-closed classification of proposals that always need owner approval.

use super::types::{EvalError, Result};

/// Return whether any touched path is policy, gate, budget or quota, pairing,
/// sandbox, secret, eval-fixture, or learning-guard code. Unsafe path syntax is rejected rather than
/// normalized into an apparently harmless location.
pub fn proposal_requires_owner_approval<I, S>(paths: I) -> Result<bool>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut saw_path = false;
    let mut sensitive = false;
    for path in paths {
        saw_path = true;
        let normalized = validate_relative_path(path.as_ref())?;
        sensitive |= is_sensitive(&normalized);
    }
    if !saw_path {
        return Err(EvalError::Validation(
            "a proposal must declare at least one touched path".into(),
        ));
    }
    Ok(sensitive)
}

fn validate_relative_path(path: &str) -> Result<String> {
    if path.trim().is_empty()
        || path.len() > 4096
        || path.starts_with(['/', '\\'])
        || path.contains('\0')
        || path.chars().any(|ch| {
            matches!(
                ch,
                '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            )
        })
    {
        return Err(EvalError::Validation(format!(
            "unsafe or empty proposal path `{path}`"
        )));
    }
    let normalized = path.replace('\\', "/");
    if normalized
        .split('/')
        .any(|component| component.is_empty() || component == "." || component == "..")
        || normalized
            .split('/')
            .next()
            .is_some_and(|first| first.contains(':'))
    {
        return Err(EvalError::Validation(format!(
            "proposal path must be normalized and repository-relative: `{path}`"
        )));
    }
    Ok(normalized.to_lowercase())
}

fn is_sensitive(path: &str) -> bool {
    if path.starts_with("crates/knobler-learn/src/evals/")
        || path.starts_with("crates/knobler-learn/src/learning_guard")
        // The golden and holdout fixtures judge every proposal, and the
        // integration tests pin the guard: neither may change unapproved.
        || path == "evals"
        || path.starts_with("evals/")
        || path.starts_with("crates/knobler-learn/tests/evals")
    {
        return true;
    }

    path.split('/').any(|component| {
        if component.contains("budget") || component.contains("billing") {
            return true;
        }
        component
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .filter(|token| !token.is_empty())
            .any(|token| {
                matches!(
                    token,
                    "policy"
                        | "policies"
                        | "quota"
                        | "quotas"
                        | "gate"
                        | "gates"
                        | "gaterunner"
                        | "pairing"
                        | "sandbox"
                        | "secret"
                        | "secrets"
                        | "guard"
                )
            })
    })
}

#[cfg(test)]
mod tests {
    use super::proposal_requires_owner_approval;

    #[test]
    fn sensitive_classification_covers_named_guards_without_aggregate_false_positive() {
        for path in [
            "crates/knobler-policy/src/lib.rs",
            "crates/knobler-gates/src/runner.rs",
            "src/budgeter.rs",
            "daemon/pairing/protocol.rs",
            "crates/knobler-learn/src/evals/lifecycle.rs",
            "crates/knobler-learn/tests/evals.rs",
            "evals/holdout.json",
            "evals/golden.json",
            "crates/knobler-manager/src/quota/ledger.rs",
        ] {
            assert!(proposal_requires_owner_approval([path]).unwrap());
        }
        assert!(!proposal_requires_owner_approval(["src/aggregate.rs"]).unwrap());
        assert!(proposal_requires_owner_approval(["../policy"]).is_err());
    }
}
