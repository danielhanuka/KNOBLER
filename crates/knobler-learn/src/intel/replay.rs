//! Recorded adapter sessions. A candidate provider CLI is not activated until
//! every recorded session replays to the same digest. Replay is injected: this
//! crate does not spawn a provider process and does not read credentials.

use super::types::{IntelError, is_safe_id, sha256_hex};

/// One recorded adapter session. The response is stored only as a digest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordedSession {
    pub provider: String,
    pub id: String,
    pub recorded_version: String,
    pub request: String,
    pub response_sha256: String,
}

impl RecordedSession {
    pub fn new(
        provider: &str,
        id: &str,
        recorded_version: &str,
        request: &str,
        response: &[u8],
    ) -> Result<Self, IntelError> {
        if !is_safe_id(provider)
            || !is_safe_id(id)
            || recorded_version.is_empty()
            || recorded_version.len() > 80
        {
            return Err(IntelError::Validation("pin"));
        }
        if recorded_version.bytes().any(|byte| byte < 0x20) || request.contains('\0') {
            return Err(IntelError::Validation("pin"));
        }
        Ok(Self {
            provider: provider.into(),
            id: id.into(),
            recorded_version: recorded_version.into(),
            request: request.into(),
            response_sha256: sha256_hex(response),
        })
    }
}

pub trait Replay {
    fn replay(
        &self,
        provider: &str,
        candidate: &str,
        session: &RecordedSession,
    ) -> Result<Vec<u8>, IntelError>;
}

/// Replay map keyed by provider, candidate version and session id.
#[derive(Clone, Debug, Default)]
pub struct MapReplay {
    pub responses: Vec<ReplayScript>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReplayScript {
    pub provider: String,
    pub version: String,
    pub session_id: String,
    pub response: Vec<u8>,
}

impl Replay for MapReplay {
    fn replay(
        &self,
        provider: &str,
        candidate: &str,
        session: &RecordedSession,
    ) -> Result<Vec<u8>, IntelError> {
        self.responses
            .iter()
            .find(|script| {
                script.provider == provider
                    && script.version == candidate
                    && script.session_id == session.id
            })
            .map(|script| script.response.clone())
            .ok_or(IntelError::Validation("replay-required"))
    }
}

/// Replay that always fails. Used when a cycle has no CLI upgrade.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoReplay;

impl Replay for NoReplay {
    fn replay(
        &self,
        _provider: &str,
        _candidate: &str,
        _session: &RecordedSession,
    ) -> Result<Vec<u8>, IntelError> {
        Err(IntelError::Validation("replay-required"))
    }
}
