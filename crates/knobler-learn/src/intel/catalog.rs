//! Pinned upstreams from `KNOBLER-3-UPSTREAM.md`, plus the advisory, registry,
//! terms and arXiv watches named by LRN-04. The catalog is the previous decision.

use std::fs;
use std::path::Path;

use super::document::{Snapshot, feed_document};
use super::types::{IntelError, SourceKind, is_safe_id, percent_decode, percent_encode};

/// One watched URL.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pin {
    pub id: String,
    pub kind: SourceKind,
    pub url: String,
    pub decision_id: Option<String>,
    pub license: Option<String>,
    pub commit: Option<String>,
    pub version: Option<String>,
    pub protocol: Option<String>,
    pub package: Option<String>,
    pub provider: Option<String>,
}

impl Pin {
    /// Document that restates the pin. A fetch of this body is a baseline.
    pub fn baseline_document(&self) -> String {
        let mut fields: Vec<(&str, &str)> = Vec::new();
        let commit = self.commit.as_deref();
        let license = self.license.as_deref();
        let version = self.version.as_deref();
        let protocol = self.protocol.as_deref();
        let package = self.package.as_deref();
        let provider = self.provider.as_deref();
        if let Some(value) = commit {
            fields.push(("commit", value));
        }
        if let Some(value) = license {
            fields.push(("license", value));
        }
        if let Some(value) = version {
            fields.push(("version", value));
        }
        if let Some(value) = protocol {
            fields.push(("protocol", value));
        }
        if let Some(value) = package {
            fields.push(("package", value));
        }
        if let Some(value) = provider {
            fields.push(("provider", value));
        }
        fields.push(("source", self.kind.as_str()));
        let changed: &str;
        let yanked: &str;
        match self.kind {
            SourceKind::Terms => {
                changed = "none";
                fields.push(("changed", changed));
            }
            SourceKind::Registry => {
                yanked = "false";
                fields.push(("yanked", yanked));
            }
            _ => {}
        }
        feed_document(&fields, "baseline\n")
    }

    pub fn catalog_snapshot(&self) -> Snapshot {
        let document = self.baseline_document();
        let mut snapshot = super::document::parse_document(document.as_bytes());
        snapshot.digest = "catalog".into();
        snapshot
    }
}

/// Ordered watch list. Ids and decision ids are unique.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinCatalog {
    pins: Vec<Pin>,
}

impl PinCatalog {
    pub fn new(pins: Vec<Pin>) -> Result<Self, IntelError> {
        let mut ids = Vec::new();
        let mut decisions = Vec::new();
        for pin in &pins {
            if !is_safe_id(&pin.id) || !valid_url(&pin.url) {
                return Err(IntelError::Validation("pin"));
            }
            if ids.contains(&pin.id.as_str()) {
                return Err(IntelError::Validation("pin"));
            }
            ids.push(pin.id.as_str());
            if let Some(decision) = &pin.decision_id {
                if !is_safe_id(decision) || decisions.contains(&decision.as_str()) {
                    return Err(IntelError::Validation("pin"));
                }
                decisions.push(decision.as_str());
            }
            match pin.kind {
                SourceKind::ProviderCli => {
                    if pin
                        .provider
                        .as_deref()
                        .is_none_or(|value| !is_safe_id(value))
                        || pin.version.as_deref().is_none_or(str::is_empty)
                    {
                        return Err(IntelError::Validation("pin"));
                    }
                }
                SourceKind::Registry => {
                    if pin.package.is_none() || pin.version.is_none() || pin.license.is_none() {
                        return Err(IntelError::Validation("pin"));
                    }
                }
                _ => {}
            }
        }
        Ok(Self { pins })
    }

    pub fn builtin() -> Self {
        Self::new(builtin_pins()).expect("builtin pin catalog is valid")
    }

    pub fn len(&self) -> usize {
        self.pins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pins.is_empty()
    }

    pub fn pins(&self) -> &[Pin] {
        &self.pins
    }

    pub fn get(&self, id: &str) -> Option<&Pin> {
        self.pins.iter().find(|pin| pin.id == id)
    }

    pub fn matching_pins(&self, package: &str) -> Vec<&Pin> {
        self.pins
            .iter()
            .filter(|pin| {
                pin.package.as_deref() == Some(package) || pin.provider.as_deref() == Some(package)
            })
            .collect()
    }

    pub fn save(&self, path: &Path) -> Result<(), IntelError> {
        let mut out = String::from("knobler-intel-catalog v1\n");
        for pin in &self.pins {
            let fields = [
                pin.id.as_str(),
                pin.kind.as_str(),
                pin.url.as_str(),
                pin.decision_id.as_deref().unwrap_or(""),
                pin.license.as_deref().unwrap_or(""),
                pin.commit.as_deref().unwrap_or(""),
                pin.version.as_deref().unwrap_or(""),
                pin.protocol.as_deref().unwrap_or(""),
                pin.package.as_deref().unwrap_or(""),
                pin.provider.as_deref().unwrap_or(""),
            ];
            out.push_str("pin");
            for field in fields {
                out.push('\t');
                out.push_str(&percent_encode(field));
            }
            out.push('\n');
        }
        fs::write(path, out)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, IntelError> {
        let text = fs::read_to_string(path)?;
        let mut lines = text.lines();
        if lines.next() != Some("knobler-intel-catalog v1") {
            return Err(IntelError::Validation("catalog"));
        }
        let mut pins = Vec::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split('\t');
            if parts.next() != Some("pin") {
                return Err(IntelError::Validation("catalog"));
            }
            let fields: Vec<String> = parts.map(percent_decode).collect::<Result<Vec<_>, _>>()?;
            if fields.len() != 10 {
                return Err(IntelError::Validation("catalog"));
            }
            pins.push(Pin {
                id: fields[0].clone(),
                kind: SourceKind::parse(&fields[1]).ok_or(IntelError::Validation("catalog"))?,
                url: fields[2].clone(),
                decision_id: none_if_empty(&fields[3]),
                license: none_if_empty(&fields[4]),
                commit: none_if_empty(&fields[5]),
                version: none_if_empty(&fields[6]),
                protocol: none_if_empty(&fields[7]),
                package: none_if_empty(&fields[8]),
                provider: none_if_empty(&fields[9]),
            });
        }
        Self::new(pins)
    }
}

fn none_if_empty(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn valid_url(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() <= 500
        && !url
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte < 0x20)
        && !has_userinfo(url)
}

fn has_userinfo(url: &str) -> bool {
    let Some(rest) = url.split_once("://").map(|(_, rest)| rest) else {
        return true;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.contains('@')
}

fn up(id: &str, repo: &str, sha: &str, license: &str, version: Option<&str>, package: &str) -> Pin {
    Pin {
        id: id.into(),
        kind: SourceKind::Upstream,
        url: format!("https://github.com/{repo}/tree/{sha}"),
        decision_id: Some(id.into()),
        license: Some(license.into()),
        commit: Some(sha.into()),
        version: version.map(str::to_string),
        protocol: None,
        package: Some(package.into()),
        provider: None,
    }
}

fn builtin_pins() -> Vec<Pin> {
    let mut pins = vec![
        up("up-openai-codex", "openai/codex", "a4f5ee362b77f5d11d0ddd4a82d408f2d8fe08dc", "Apache-2.0", Some("rust-v0.174.0"), "openai/codex"),
        up("up-openhands-sdk", "OpenHands/software-agent-sdk", "5e7f386cc462f7f4b41ed9fe05489cd397580c66", "MIT", Some("v1.66.0"), "OpenHands/software-agent-sdk"),
        up("up-t3code", "pingdotgg/t3code", "e7a610766fd8f8d3b8a94406bc4649dc343304a9", "MIT", Some("v0.1.13"), "pingdotgg/t3code"),
        up("up-orca", "stablyai/orca", "c847ca05ab9edd8cfa4c8e791c7192b9025d39a3", "MIT", Some("v1.4.291"), "stablyai/orca"),
        up("up-ghostty", "ghostty-org/ghostty", "d0c242fd378408a890a7490748b03f9099af87b1", "MIT", None, "ghostty-org/ghostty"),
        up("up-swiftterm", "migueldeicaza/SwiftTerm", "73aeaec573503a3d81b56565dfc93b52cb68fa17", "MIT", Some("v1.99.5"), "migueldeicaza/SwiftTerm"),
        up("up-monaco", "microsoft/monaco-editor", "e9e9150579fa9c3681559eb8370e8df10d9f01b3", "MIT", Some("v0.58.0"), "microsoft/monaco-editor"),
        up("up-codemirror-view", "codemirror/view", "fbff59ba004d80d8c914f64c42586387b08706ac", "MIT", None, "codemirror/view"),
        up("up-apple-container", "apple/container", "6b603f16e0a0e66ec1aa2f835bcbad5d2682567c", "Apache-2.0", Some("1.7.1"), "apple/container"),
        up("up-cua", "trycua/cua", "0b7a14ae514900f65eae7da871795c2e09a86823", "MIT", Some("cua-spaces-v0.41.59"), "trycua/cua"),
        up("up-axorcist", "openclaw/AXorcist", "9c4116ca858067fb0d2c3d3d2bc761cc89665ad9", "MIT", Some("v0.2.3"), "openclaw/AXorcist"),
        up("up-peekaboo", "openclaw/Peekaboo", "626f649bf25019a3d2cf999e0f56673a415b0b66", "MIT", Some("v4.9.10"), "openclaw/Peekaboo"),
        up("up-playwright", "microsoft/playwright", "2cfa0bc6777a4b385a39d02c398738c850f03602", "Apache-2.0", Some("v1.65.2"), "microsoft/playwright"),
        up("up-compound-plugin", "EveryInc/compound-engineering-plugin", "fc5b828b43fbed47dc05e07dd9d1967b0b1bce13", "MIT", Some("compound-engineering-v3.40.0"), "EveryInc/compound-engineering-plugin"),
        up("up-graphiti", "getzep/graphiti", "736cc2a1bf96a375242c94d2642b5ecb1b1fe1e2", "Apache-2.0", Some("mcp-v1.1.5"), "getzep/graphiti"),
        up("up-cognee", "topoteretes/cognee", "351fc3274bd7697307e5caec3cd487fdcac62329", "Apache-2.0", Some("v1.6.12"), "topoteretes/cognee"),
        up("up-camel", "google-research/camel-prompt-injection", "f083b6b396399d3b3c7f2ddaf613a5945eaf32d8", "Apache-2.0", None, "google-research/camel-prompt-injection"),
        up("up-ollama", "ollama/ollama", "5823000cfc7ce4f4d30b291503eeedd0441a9510", "MIT", Some("v0.40.21"), "ollama/ollama"),
        up("up-mlx", "ml-explore/mlx", "5beed19d43ebc0116c21bd14b46c85d28809c136", "MIT", Some("v0.32.5"), "ml-explore/mlx"),
        up("up-llama-cpp", "ggml-org/llama.cpp", "7f6ead10de4fdc3ddd5028db4de6d1dd3d8694b2", "MIT", Some("v1.1.1"), "ggml-org/llama.cpp"),
        up("up-grok-build", "xai-org/grok-build", "2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8", "Apache-2.0", None, "xai-org/grok-build"),
        Pin {
            id: "cli-codex".into(),
            kind: SourceKind::ProviderCli,
            url: "https://github.com/openai/codex/releases/tag/rust-v0.174.0".into(),
            decision_id: Some("cli-codex".into()),
            license: None,
            commit: None,
            version: Some("rust-v0.174.0".into()),
            protocol: None,
            package: Some("openai/codex".into()),
            provider: Some("codex".into()),
        },
        Pin {
            id: "cli-ollama".into(),
            kind: SourceKind::ProviderCli,
            url: "https://github.com/ollama/ollama/releases/tag/v0.40.21".into(),
            decision_id: Some("cli-ollama".into()),
            license: None,
            commit: None,
            version: Some("v0.40.21".into()),
            protocol: None,
            package: Some("ollama/ollama".into()),
            provider: Some("ollama".into()),
        },
        Pin {
            id: "terms-codex".into(),
            kind: SourceKind::Terms,
            url: "https://developers.openai.com/codex/auth".into(),
            decision_id: Some("terms-codex".into()),
            license: None,
            commit: None,
            version: None,
            protocol: None,
            package: None,
            provider: Some("codex".into()),
        },
        Pin {
            id: "terms-gemini".into(),
            kind: SourceKind::Terms,
            url: "https://geminicli.com/docs/get-started/authentication/".into(),
            decision_id: Some("terms-gemini".into()),
            license: None,
            commit: None,
            version: None,
            protocol: None,
            package: None,
            provider: Some("gemini".into()),
        },
        Pin {
            id: "feed-nvd".into(),
            kind: SourceKind::Nvd,
            url: "https://services.nvd.nist.gov/rest/json/cves/2.0".into(),
            decision_id: Some("feed-nvd".into()),
            license: None,
            commit: None,
            version: None,
            protocol: None,
            package: None,
            provider: None,
        },
        Pin {
            id: "feed-ghsa".into(),
            kind: SourceKind::Ghsa,
            url: "https://api.github.com/advisories".into(),
            decision_id: Some("feed-ghsa".into()),
            license: None,
            commit: None,
            version: None,
            protocol: None,
            package: None,
            provider: None,
        },
        Pin {
            id: "reg-npm-monaco".into(),
            kind: SourceKind::Registry,
            url: "https://registry.npmjs.org/monaco-editor".into(),
            decision_id: Some("reg-npm-monaco".into()),
            license: Some("MIT".into()),
            commit: None,
            version: Some("0.58.0".into()),
            protocol: None,
            package: Some("monaco-editor".into()),
            provider: None,
        },
        Pin {
            id: "reg-npm-playwright".into(),
            kind: SourceKind::Registry,
            url: "https://registry.npmjs.org/playwright".into(),
            decision_id: Some("reg-npm-playwright".into()),
            license: Some("Apache-2.0".into()),
            commit: None,
            version: Some("1.65.2".into()),
            protocol: None,
            package: Some("playwright".into()),
            provider: None,
        },
        Pin {
            id: "feed-arxiv".into(),
            kind: SourceKind::Arxiv,
            url: "https://export.arxiv.org/api/query?search_query=cat:cs.CR&sortBy=submittedDate&sortOrder=descending&max_results=5".into(),
            decision_id: None,
            license: None,
            commit: None,
            version: None,
            protocol: None,
            package: None,
            provider: None,
        },
    ];
    pins.sort_by(|left, right| left.id.cmp(&right.id));
    pins
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_covers_the_upstream_table_and_round_trips() {
        let catalog = PinCatalog::builtin();
        assert_eq!(
            catalog
                .pins()
                .iter()
                .filter(|pin| pin.kind == SourceKind::Upstream)
                .count(),
            21
        );
        assert!(catalog.get("feed-nvd").is_some());
        assert!(catalog.get("feed-ghsa").is_some());
        assert!(catalog.get("feed-arxiv").is_some());
        assert!(catalog.get("cli-codex").is_some());
        assert!(catalog.matching_pins("openai/codex").len() >= 2);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("catalog.txt");
        catalog.save(&path).unwrap();
        assert_eq!(PinCatalog::load(&path).unwrap(), catalog);
    }
}
