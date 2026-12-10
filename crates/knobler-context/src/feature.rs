//! The feature switch. Context packs remain off until authenticated
//! gate-runner evidence is available.

use crate::bench::Comparison;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureDecision {
    pub enabled: bool,
    pub reason: String,
}

/// Context packs are held off until the crate has a trusted recorded-session
/// ingestion path. A caller-created [`Comparison`] is measurement data, not
/// proof of gate-runner provenance.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Feature {
    pub enabled: bool,
}

/// Fewest recorded sessions a comparison needs before it can enable the feature.
pub const MIN_SESSIONS: usize = 20;

pub fn decide(c: &Comparison) -> FeatureDecision {
    let _ = c;
    FeatureDecision {
        enabled: false,
        reason: "authenticated gate-runner session evidence unavailable; context packs stay off"
            .into(),
    }
}

impl Feature {
    pub fn from_comparison(c: &Comparison) -> Self {
        Self {
            enabled: decide(c).enabled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_stay_off() {
        // A default comparison has no recorded sessions, so the feature stays
        // off even before any other condition is examined.
        assert!(!Feature::default().enabled);
        assert!(!Feature::from_comparison(&Comparison::default()).enabled);
        assert!(!decide(&Comparison::default()).enabled);
    }

    #[test]
    fn caller_fabricated_recorded_summary_cannot_enable() {
        let fabricated = Comparison {
            sessions: 20,
            recorded_sessions: 20,
            baseline_tokens: 100,
            pack_tokens: 50,
            verified_baseline: 20,
            verified_with_pack: 20,
        };
        let decision = decide(&fabricated);
        assert!(!decision.enabled);
        assert!(decision.reason.contains("evidence unavailable"));
        assert!(!Feature::from_comparison(&fabricated).enabled);
    }
}
