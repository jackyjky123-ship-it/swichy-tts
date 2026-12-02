pub mod edge;
pub mod gemini;

use crate::error::ProviderError;
use crate::models::{HealthStatus, ProviderId, VoiceInfo, VoiceParams};
use async_trait::async_trait;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct SynthesizeChunkRequest {
    pub text: String,
    pub voice_id: String,
    pub model: Option<String>,
    pub params: VoiceParams,
    pub output_path: PathBuf,
    pub api_key: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SynthesizeChunkResult {
    pub output_path: PathBuf,
    pub bytes: u64,
}

#[async_trait]
pub trait TtsProvider: Send + Sync {
    fn id(&self) -> ProviderId;
    async fn health(&self) -> HealthStatus;
    async fn list_voices(&self) -> Result<Vec<VoiceInfo>, ProviderError>;
    async fn synthesize_chunk(
        &self,
        req: &SynthesizeChunkRequest,
    ) -> Result<SynthesizeChunkResult, ProviderError>;
}
