use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Khmer,
    English,
    Mixed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    Edge,
    Gemini,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PairStrategy {
    EdgeVsGemini,
    TwoEdgeVoices,
    EdgeTwoPaces,
    TwoGemini,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CandidateSlot {
    A,
    B,
}

impl CandidateSlot {
    pub fn as_str(&self) -> &'static str {
        match self {
            CandidateSlot::A => "A",
            CandidateSlot::B => "B",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CandidateStatus {
    Waiting,
    Generating,
    Ready,
    FromCache,
    Failed,
    Interrupted,
    Cancelled,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Mp3,
    Wav,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub locale: String,
    pub gender: String,
    pub provider: ProviderId,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VoiceParams {
    pub rate: Option<String>,
    pub pitch: Option<String>,
    pub volume: Option<String>,
    pub style: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionSpec {
    pub provider: ProviderId,
    pub model: Option<String>,
    pub voice_id: String,
    pub voice_label: String,
    pub params: VoiceParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationRequest {
    pub text: String,
    pub override_language: Option<Language>,
    pub pair_strategy: PairStrategy,
    pub version_a: VersionSpec,
    pub version_b: VersionSpec,
    pub api_key_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreflightResult {
    pub valid: bool,
    pub validation_error: Option<String>,
    pub trimmed_text: String,
    pub char_count: usize,
    pub detected_language: Language,
    pub effective_language: Language,
    pub mixed_script_notice: bool,
    pub chunk_count: usize,
    pub cached_chunks_a: usize,
    pub cached_chunks_b: usize,
    pub gemini_requests_needed: u32,
    pub gemini_remaining: Option<u32>,
    pub blocked_by_quota: bool,
    pub quota_snapshot: Option<QuotaSnapshot>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QuotaState {
    UnderLimit,
    LimitNotSet,
    LimitReached,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QuotaSource {
    UserSet,
    LearnedFromError,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaSnapshot {
    pub project_label: String,
    pub model: String,
    pub used_today: u32,
    pub daily_limit: Option<u32>,
    pub source: QuotaSource,
    pub state: QuotaState,
    pub is_low: bool,
    pub remaining: Option<u32>,
    pub reset_utc: String,
    pub reset_in_seconds: i64,
    pub reset_local_hhmm: String,
    pub edge_generated_today: u32,
    pub cooldown_seconds: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateView {
    pub id: String,
    pub generation_id: String,
    pub slot: CandidateSlot,
    pub provider: ProviderId,
    pub model: Option<String>,
    pub voice_id: String,
    pub voice_label: String,
    pub params: VoiceParams,
    pub status: CandidateStatus,
    pub completed_chunks: usize,
    pub total_chunks: usize,
    pub audio_path: Option<String>,
    pub duration_ms: Option<u64>,
    pub rms_dbfs: Option<f32>,
    pub level_match_gain_db: Option<f32>,
    pub peaks: Vec<f32>,
    pub error_message: Option<String>,
    pub error_kind: Option<crate::error::ProviderErrorKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationDetail {
    pub id: String,
    pub text: String,
    pub detected_language: Language,
    pub override_language: Option<Language>,
    pub pair_strategy: PairStrategy,
    pub chosen_slot: Option<CandidateSlot>,
    pub title: String,
    pub created_at: String,
    pub candidate_a: CandidateView,
    pub candidate_b: CandidateView,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationSummary {
    pub id: String,
    pub title: String,
    pub detected_language: Language,
    pub pair_strategy: PairStrategy,
    pub chosen_slot: Option<CandidateSlot>,
    pub has_interrupted: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyRecord {
    pub id: String,
    pub provider: ProviderId,
    pub nickname: String,
    pub project_label: String,
    pub keychain_ref: String,
    pub masked_preview: String,
    pub model_id: String,
    pub lite_khmer_verified: bool,
    pub last_tested_at: Option<String>,
    pub last_test_ok: Option<bool>,
    pub last_test_message: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub ui_language: String,
    pub default_pair_strategy: PairStrategy,
    pub retention_days: u32,
    pub first_run_completed: bool,
    pub level_match_enabled: bool,
    pub strip_zwsp: bool,
    pub helper_manifest_url: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ui_language: "en".to_string(),
            default_pair_strategy: PairStrategy::TwoEdgeVoices,
            retention_days: 30,
            first_run_completed: false,
            level_match_enabled: true,
            strip_zwsp: false,
            helper_manifest_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthStatus {
    pub ok: bool,
    pub helper_version: Option<String>,
    pub edge_tts_version: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CoreEvent {
    CandidateProgress {
        generation_id: String,
        slot: CandidateSlot,
        completed_chunks: usize,
        total_chunks: usize,
    },
    CandidateReady {
        generation_id: String,
        candidate: CandidateView,
    },
    CandidateFailed {
        generation_id: String,
        candidate: CandidateView,
    },
    QuotaUpdated {
        snapshot: QuotaSnapshot,
    },
    CooldownTick {
        generation_id: String,
        slot: CandidateSlot,
        seconds_remaining: u64,
    },
}
