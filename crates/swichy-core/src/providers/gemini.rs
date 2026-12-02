use crate::audio::normalize_gemini_audio;
use crate::error::{redact_secrets, ProviderError, ProviderErrorKind};
use crate::models::{HealthStatus, ProviderId, VoiceInfo};
use crate::providers::{SynthesizeChunkRequest, SynthesizeChunkResult, TtsProvider};
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.8-flash-tts";
pub const DEFAULT_GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com";

pub fn prebuilt_gemini_voices() -> Vec<VoiceInfo> {
    let names = [
        ("Kore", "Female"),
        ("Puck", "Male"),
        ("Zephyr", "Female"),
        ("Aoede", "Female"),
        ("Charon", "Male"),
        ("Fenrir", "Male"),
        ("Leda", "Female"),
        ("Orus", "Male"),
        ("Callirrhoe", "Female"),
        ("Autonoe", "Female"),
        ("Enceladus", "Male"),
        ("Iapetus", "Male"),
        ("Umbriel", "Male"),
        ("Algieba", "Male"),
        ("Despina", "Female"),
        ("Erinome", "Female"),
        ("Algenib", "Male"),
        ("Rasalgethi", "Male"),
        ("Laomedeia", "Female"),
        ("Achernar", "Female"),
        ("Alnilam", "Male"),
        ("Schedar", "Male"),
        ("Gacrux", "Female"),
        ("Pulcherrima", "Female"),
        ("Achird", "Male"),
        ("Zubenelgenubi", "Male"),
        ("Vindemiatrix", "Female"),
        ("Sadachbia", "Male"),
        ("Sadaltager", "Male"),
        ("Sulafat", "Female"),
    ];
    names
        .into_iter()
        .map(|(n, g)| VoiceInfo {
            id: n.to_string(),
            name: format!("{n} (Gemini)"),
            locale: "multilingual".to_string(),
            gender: g.to_string(),
            provider: ProviderId::Gemini,
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerateContentRequest<'a> {
    contents: Vec<ContentItem<'a>>,
    generation_config: GenerationConfig<'a>,
}

#[derive(Serialize)]
struct ContentItem<'a> {
    role: &'a str,
    parts: Vec<ContentPart<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ContentPart<'a> {
    text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    speech_metadata: Option<SpeechMetadata<'a>>,
}

#[derive(Serialize)]
struct SpeechMetadata<'a> {
    style: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerationConfig<'a> {
    response_modalities: Vec<&'a str>,
    speech_config: SpeechConfig<'a>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpeechConfig<'a> {
    voice_config: VoiceConfig<'a>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VoiceConfig<'a> {
    prebuilt_voice_config: PrebuiltVoiceConfig<'a>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrebuiltVoiceConfig<'a> {
    voice_name: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GenerateContentResponse {
    candidates: Option<Vec<ResponseCandidate>>,
}

#[derive(Deserialize)]
struct ResponseCandidate {
    content: Option<ResponseContent>,
}

#[derive(Deserialize)]
struct ResponseContent {
    parts: Option<Vec<ResponsePart>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResponsePart {
    inline_data: Option<InlineData>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InlineData {
    mime_type: Option<String>,
    data: Option<String>,
}

pub struct GeminiProvider {
    client: reqwest::Client,
    base_url: String,
    default_model: String,
}

impl GeminiProvider {
    pub fn new(base_url: impl Into<String>, default_model: impl Into<String>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(45))
            .build()
            .expect("reqwest client");
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            default_model: default_model.into(),
        }
    }

    pub fn with_timeout(
        base_url: impl Into<String>,
        default_model: impl Into<String>,
        timeout: Duration,
    ) -> Self {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .expect("reqwest client");
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            default_model: default_model.into(),
        }
    }

    pub fn default_production() -> Self {
        Self::new(DEFAULT_GEMINI_BASE_URL, DEFAULT_GEMINI_MODEL)
    }

    fn parse_error_response(status: u16, body: &str, secrets: &[String]) -> ProviderError {
        let safe_body = redact_secrets(body, secrets);

        if status == 400 || status == 403 || status == 401 {
            return ProviderError {
                kind: ProviderErrorKind::Auth,
                message: "Google rejected this key.".to_string(),
                retry_after_secs: None,
                learned_daily_limit: None,
                http_status: Some(status),
            };
        }

        if status == 429 {
            let parsed_json: Option<serde_json::Value> = serde_json::from_str(&safe_body).ok();
            let mut is_daily = false;
            let mut learned_limit: Option<u32> = None;
            let mut retry_secs: Option<u64> = None;

            if let Some(ref val) = parsed_json {
                let details = val
                    .get("error")
                    .and_then(|e| e.get("details"))
                    .and_then(|d| d.as_array());
                if let Some(arr) = details {
                    for d in arr {
                        let dtype = d.get("@type").and_then(|t| t.as_str()).unwrap_or("");
                        if dtype.contains("RetryInfo") {
                            if let Some(delay) = d.get("retryDelay").and_then(|r| r.as_str()) {
                                let num_str = delay.trim_end_matches('s');
                                if let Ok(f) = num_str.parse::<f64>() {
                                    retry_secs = Some(f.ceil().max(1.0) as u64);
                                }
                            }
                        }
                        if dtype.contains("QuotaFailure") {
                            if let Some(violations) = d.get("violations").and_then(|v| v.as_array()) {
                                for v in violations {
                                    let qid = v
                                        .get("quotaId")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_ascii_lowercase();
                                    let qmetric = v
                                        .get("quotaMetric")
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("")
                                        .to_ascii_lowercase();
                                    if qid.contains("perday")
                                        || qid.contains("requests_per_day")
                                        || qmetric.contains("per_day")
                                        || qmetric.contains("requests_per_day")
                                    {
                                        is_daily = true;
                                    }
                                    if let Some(qv) = v.get("quotaValue") {
                                        if let Some(n) = qv.as_u64() {
                                            learned_limit = Some(n as u32);
                                        } else if let Some(s) = qv.as_str() {
                                            if let Ok(n) = s.parse::<u32>() {
                                                learned_limit = Some(n);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let lower = safe_body.to_ascii_lowercase();
            if !is_daily
                && (lower.contains("perday")
                    || lower.contains("per day")
                    || lower.contains("daily"))
            {
                is_daily = true;
            }

            if is_daily {
                return ProviderError {
                    kind: ProviderErrorKind::DailyLimit,
                    message: "Gemini daily quota limit reached.".to_string(),
                    retry_after_secs: None,
                    learned_daily_limit: learned_limit,
                    http_status: Some(429),
                };
            }

            return ProviderError {
                kind: ProviderErrorKind::PerMinuteLimit,
                message: "Gemini rate limit reached. Waiting to retry.".to_string(),
                retry_after_secs: retry_secs.or(Some(15)),
                learned_daily_limit: None,
                http_status: Some(429),
            };
        }

        ProviderError {
            kind: ProviderErrorKind::Other,
            message: format!("Gemini returned HTTP {status}."),
            retry_after_secs: None,
            learned_daily_limit: None,
            http_status: Some(status),
        }
    }
}

#[async_trait]
impl TtsProvider for GeminiProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Gemini
    }

    async fn health(&self) -> HealthStatus {
        HealthStatus {
            ok: true,
            helper_version: None,
            edge_tts_version: None,
            message: "Gemini HTTPS client ready".to_string(),
        }
    }

    async fn list_voices(&self) -> Result<Vec<VoiceInfo>, ProviderError> {
        Ok(prebuilt_gemini_voices())
    }

    async fn synthesize_chunk(
        &self,
        req: &SynthesizeChunkRequest,
    ) -> Result<SynthesizeChunkResult, ProviderError> {
        let api_key = req.api_key.as_deref().ok_or_else(|| {
            ProviderError::new(
                ProviderErrorKind::Auth,
                "No Gemini API key configured.",
            )
        })?;
        let secrets = vec![api_key.to_string()];

        let model = req
            .model
            .as_deref()
            .filter(|m| !m.is_empty())
            .unwrap_or(&self.default_model);

        let url = format!("{}/v1beta/models/{}:generateContent", self.base_url, model);

        let style_opt = req
            .params
            .style
            .as_deref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());

        let payload = GenerateContentRequest {
            contents: vec![ContentItem {
                role: "user",
                parts: vec![ContentPart {
                    text: &req.text,
                    speech_metadata: style_opt.map(|style| SpeechMetadata { style }),
                }],
            }],
            generation_config: GenerationConfig {
                response_modalities: vec!["AUDIO"],
                speech_config: SpeechConfig {
                    voice_config: VoiceConfig {
                        prebuilt_voice_config: PrebuiltVoiceConfig {
                            voice_name: &req.voice_id,
                        },
                    },
                },
            },
        };

        let resp = self
            .client
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&payload)
            .send()
            .await
            .map_err(|e| {
                ProviderError::new(
                    ProviderErrorKind::Network,
                    format!("No connection to Gemini: {e}"),
                )
                .with_secrets_redacted(&secrets)
            })?;

        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();

        if status != 200 {
            return Err(Self::parse_error_response(status, &body, &secrets));
        }

        let parsed: GenerateContentResponse = serde_json::from_str(&body).map_err(|e| {
            ProviderError::new(
                ProviderErrorKind::EmptyAudio,
                format!("Gemini returned an unreadable response: {e}"),
            )
        })?;

        let inline = parsed
            .candidates
            .and_then(|mut c| if c.is_empty() { None } else { Some(c.remove(0)) })
            .and_then(|c| c.content)
            .and_then(|c| c.parts)
            .and_then(|parts| parts.into_iter().find_map(|p| p.inline_data));

        let Some(inline_data) = inline else {
            return Err(ProviderError::new(
                ProviderErrorKind::EmptyAudio,
                "Gemini returned no audio data.",
            ));
        };

        let Some(b64) = inline_data.data.filter(|d| !d.trim().is_empty()) else {
            return Err(ProviderError::new(
                ProviderErrorKind::EmptyAudio,
                "Gemini returned an empty audio payload.",
            ));
        };

        let raw_bytes = BASE64.decode(b64.trim()).map_err(|e| {
            ProviderError::new(
                ProviderErrorKind::EmptyAudio,
                format!("Invalid base64 audio from Gemini: {e}"),
            )
        })?;

        let wav_bytes =
            normalize_gemini_audio(&raw_bytes, inline_data.mime_type.as_deref()).map_err(|e| {
                ProviderError::new(ProviderErrorKind::EmptyAudio, e.to_string())
            })?;

        if let Some(parent) = req.output_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                ProviderError::new(ProviderErrorKind::Other, format!("Disk write error: {e}"))
            })?;
        }
        std::fs::write(&req.output_path, &wav_bytes).map_err(|e| {
            ProviderError::new(ProviderErrorKind::Other, format!("Disk write error: {e}"))
        })?;

        Ok(SynthesizeChunkResult {
            output_path: req.output_path.clone(),
            bytes: wav_bytes.len() as u64,
        })
    }
}
