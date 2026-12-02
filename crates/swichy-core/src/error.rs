use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use thiserror::Error;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderErrorKind {
    Network,
    Auth,
    PerMinuteLimit,
    DailyLimit,
    EmptyAudio,
    Blocked,
    HelperUnavailable,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, Error)]
#[error("{message}")]
pub struct ProviderError {
    pub kind: ProviderErrorKind,
    pub message: String,
    pub retry_after_secs: Option<u64>,
    pub learned_daily_limit: Option<u32>,
    pub http_status: Option<u16>,
}

impl ProviderError {
    pub fn new(kind: ProviderErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: redact_secrets(&message.into(), &[]),
            retry_after_secs: None,
            learned_daily_limit: None,
            http_status: None,
        }
    }

    pub fn with_secrets_redacted(mut self, secrets: &[String]) -> Self {
        self.message = redact_secrets(&self.message, secrets);
        self
    }
}

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Validation error: {0}")]
    Validation(String),
    #[error("Storage error: {0}")]
    Storage(#[from] rusqlite::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("OS keychain is unavailable: {0}")]
    KeychainUnavailable(String),
    #[error("Vault is locked or password is invalid")]
    VaultLocked,
    #[error("Provider error: {0}")]
    Provider(#[from] ProviderError),
    #[error("Audio error: {0}")]
    Audio(String),
    #[error("Quota limit reached")]
    QuotaReached,
    #[error("Destination file already exists: {0}")]
    FileExists(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Cancelled")]
    Cancelled,
}

fn api_key_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"AIza[A-Za-z0-9_\-]{12,}").expect("valid regex"))
}

/// Redact anything shaped like a Google API key plus any explicitly supplied secret strings.
pub fn redact_secrets(input: &str, known_secrets: &[String]) -> String {
    let mut out = api_key_regex().replace_all(input, "[REDACTED_KEY]").into_owned();
    for secret in known_secrets {
        if !secret.is_empty() && out.contains(secret.as_str()) {
            out = out.replace(secret.as_str(), "[REDACTED_KEY]");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_google_key_shapes_and_known_secrets() {
        let msg = "Request failed with AIzaSySWICHY_TEST_CANARY_KEY_9999 and custom-secret-123";
        let redacted = redact_secrets(msg, &["custom-secret-123".to_string()]);
        assert!(!redacted.contains("AIzaSySWICHY"));
        assert!(!redacted.contains("custom-secret-123"));
        assert!(redacted.contains("[REDACTED_KEY]"));
    }
}
