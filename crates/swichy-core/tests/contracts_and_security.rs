use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use std::sync::Arc;
use std::time::Duration;
use swichy_core::audio::{analyze_audio, export_audio, normalize_gemini_audio};
use swichy_core::error::ProviderErrorKind;
use swichy_core::models::{
    ApiKeyRecord, CandidateStatus, ExportFormat, GenerationRequest, PairStrategy, ProviderId,
    QuotaSource, QuotaState, VersionSpec, VoiceParams,
};
use swichy_core::orchestrator::Orchestrator;
use swichy_core::providers::edge::{EdgeProvider, EdgeRunnerConfig};
use swichy_core::providers::gemini::GeminiProvider;
use swichy_core::providers::{SynthesizeChunkRequest, TtsProvider};
use swichy_core::secrets::SecretManager;
use swichy_core::storage::Storage;
use tempfile::tempdir;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn make_test_wav_bytes(samples_count: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 24_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    {
        let cursor = std::io::Cursor::new(&mut out);
        let mut writer = hound::WavWriter::new(cursor, spec).unwrap();
        for i in 0..samples_count {
            let sample = ((i as f32 * 0.1).sin() * 8000.0) as i16;
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();
    }
    out
}

#[tokio::test]
async fn gemini_contract_200_wav_and_raw_pcm() {
    let server = MockServer::start().await;
    let wav_bytes = make_test_wav_bytes(2400);
    let b64_wav = BASE64.encode(&wav_bytes);

    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.8-flash-tts:generateContent"))
        .and(header("x-goog-api-key", "test-key-123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "candidates": [{
                "content": {
                    "parts": [{
                        "inlineData": {
                            "mimeType": "audio/wav",
                            "data": b64_wav
                        }
                    }]
                }
            }]
        })))
        .mount(&server)
        .await;

    let dir = tempdir().unwrap();
    let out_wav = dir.path().join("out.wav");
    let provider = GeminiProvider::new(server.uri(), "gemini-3.8-flash-tts");
    let res = provider
        .synthesize_chunk(&SynthesizeChunkRequest {
            text: "សួស្តី".into(),
            voice_id: "Kore".into(),
            model: None,
            params: VoiceParams {
                style: Some("warm".into()),
                ..Default::default()
            },
            output_path: out_wav.clone(),
            api_key: Some("test-key-123".into()),
        })
        .await
        .unwrap();

    assert!(res.bytes > 44);
    let metrics = analyze_audio(&out_wav).unwrap();
    assert!(metrics.duration_ms >= 90);

    // Also test raw PCM wrapping + MP3 export
    let raw_pcm = vec![0x10u8, 0x00, 0x20, 0x00].repeat(600);
    let wrapped = normalize_gemini_audio(&raw_pcm, Some("audio/L16;codec=pcm;rate=24000")).unwrap();
    assert_eq!(&wrapped[0..4], b"RIFF");

    let mp3_out = dir.path().join("exported.mp3");
    export_audio(&out_wav, &mp3_out, ExportFormat::Mp3, false).unwrap();
    assert!(mp3_out.exists());
    assert!(std::fs::metadata(&mp3_out).unwrap().len() > 100);
}

#[tokio::test]
async fn gemini_contract_400_403_429_daily_per_minute_empty_and_timeout() {
    let server = MockServer::start().await;
    let provider = GeminiProvider::with_timeout(
        server.uri(),
        "gemini-3.8-flash-tts",
        Duration::from_millis(200),
    );
    let dir = tempdir().unwrap();

    // 403 Auth
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-auth:generateContent"))
        .respond_with(ResponseTemplate::new(403).set_body_string("API_KEY_INVALID"))
        .mount(&server)
        .await;
    let err = provider
        .synthesize_chunk(&SynthesizeChunkRequest {
            text: "hi".into(),
            voice_id: "Kore".into(),
            model: Some("m-auth".into()),
            params: Default::default(),
            output_path: dir.path().join("1.wav"),
            api_key: Some("k".into()),
        })
        .await
        .unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Auth);

    // 429 Daily Quota with quotaValue=20
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-daily:generateContent"))
        .respond_with(ResponseTemplate::new(429).set_body_json(serde_json::json!({
            "error": {
                "code": 429,
                "message": "Resource exhausted",
                "details": [{
                    "@type": "type.googleapis.com/google.rpc.QuotaFailure",
                    "violations": [{
                        "quotaId": "GenerateRequestsPerDayPerProjectPerModel-FreeTier",
                        "quotaValue": "20"
                    }]
                }]
            }
        })))
        .mount(&server)
        .await;
    let err = provider
        .synthesize_chunk(&SynthesizeChunkRequest {
            text: "hi".into(),
            voice_id: "Kore".into(),
            model: Some("m-daily".into()),
            params: Default::default(),
            output_path: dir.path().join("2.wav"),
            api_key: Some("k".into()),
        })
        .await
        .unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::DailyLimit);
    assert_eq!(err.learned_daily_limit, Some(20));

    // 429 Per-minute with RetryInfo
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-rpm:generateContent"))
        .respond_with(ResponseTemplate::new(429).set_body_json(serde_json::json!({
            "error": {
                "code": 429,
                "details": [{
                    "@type": "type.googleapis.com/google.rpc.RetryInfo",
                    "retryDelay": "7s"
                }]
            }
        })))
        .mount(&server)
        .await;
    let err = provider
        .synthesize_chunk(&SynthesizeChunkRequest {
            text: "hi".into(),
            voice_id: "Kore".into(),
            model: Some("m-rpm".into()),
            params: Default::default(),
            output_path: dir.path().join("3.wav"),
            api_key: Some("k".into()),
        })
        .await
        .unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::PerMinuteLimit);
    assert_eq!(err.retry_after_secs, Some(7));

    // Empty body 200
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-empty:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "candidates": [{ "content": { "parts": [] } }]
        })))
        .mount(&server)
        .await;
    let err = provider
        .synthesize_chunk(&SynthesizeChunkRequest {
            text: "hi".into(),
            voice_id: "Kore".into(),
            model: Some("m-empty".into()),
            params: Default::default(),
            output_path: dir.path().join("4.wav"),
            api_key: Some("k".into()),
        })
        .await
        .unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::EmptyAudio);

    // Hung connection timeout
    Mock::given(method("POST"))
        .and(path("/v1beta/models/m-hang:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(2)))
        .mount(&server)
        .await;
    let err = provider
        .synthesize_chunk(&SynthesizeChunkRequest {
            text: "hi".into(),
            voice_id: "Kore".into(),
            model: Some("m-hang".into()),
            params: Default::default(),
            output_path: dir.path().join("5.wav"),
            api_key: Some("k".into()),
        })
        .await
        .unwrap_err();
    assert_eq!(err.kind, ProviderErrorKind::Network);
}

#[tokio::test]
async fn security_canary_key_never_leaks_into_db_or_errors_and_daily_429_updates_quota() {
    let canary_key = "AIzaSySWICHY_TEST_CANARY_KEY_9999";
    let dir = tempdir().unwrap();
    let storage = Storage::open(dir.path()).unwrap();
    let secrets = SecretManager::new(dir.path());
    secrets.set_session_only_mode();
    secrets.store_secret("key-ref-1", canary_key).unwrap();

    storage
        .upsert_api_key(&ApiKeyRecord {
            id: "k1".into(),
            provider: ProviderId::Gemini,
            nickname: "Test".into(),
            project_label: "proj-test".into(),
            keychain_ref: "key-ref-1".into(),
            masked_preview: SecretManager::mask_key(canary_key),
            model_id: "gemini-3.8-flash-tts".into(),
            lite_khmer_verified: false,
            last_tested_at: None,
            last_test_ok: None,
            last_test_message: None,
            created_at: chrono::Utc::now().to_rfc3339(),
        })
        .unwrap();

    let server = MockServer::start().await;
    // Server echoes the canary key in a 403/429 error body to test redaction!
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.8-flash-tts:generateContent"))
        .respond_with(ResponseTemplate::new(429).set_body_json(serde_json::json!({
            "error": {
                "code": 429,
                "message": format!("Quota exceeded for key {canary_key}"),
                "details": [{
                    "@type": "type.googleapis.com/google.rpc.QuotaFailure",
                    "violations": [{
                        "quotaId": "RequestsPerDayPerProject",
                        "quotaValue": "20"
                    }]
                }]
            }
        })))
        .mount(&server)
        .await;

    let edge = Arc::new(EdgeProvider::new(EdgeRunnerConfig::Binary(
        dir.path().join("missing-edge"),
    )));
    let gemini = Arc::new(GeminiProvider::new(server.uri(), "gemini-3.8-flash-tts"));
    let orch = Orchestrator::new(storage.clone(), secrets, edge, gemini);

    let req = GenerationRequest {
        text: "Hello test.".into(),
        override_language: None,
        pair_strategy: PairStrategy::TwoGemini,
        version_a: VersionSpec {
            provider: ProviderId::Gemini,
            model: Some("gemini-3.8-flash-tts".into()),
            voice_id: "Kore".into(),
            voice_label: "Kore".into(),
            params: VoiceParams::default(),
        },
        version_b: VersionSpec {
            provider: ProviderId::Gemini,
            model: Some("gemini-3.8-flash-tts".into()),
            voice_id: "Puck".into(),
            voice_label: "Puck".into(),
            params: VoiceParams::default(),
        },
        api_key_id: Some("k1".into()),
    };

    let detail = orch.start_generation(req).await.unwrap();

    // Wait briefly for async candidate tasks to hit the mock 429
    let mut final_detail = detail.clone();
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        final_detail = storage.get_generation(&detail.id).unwrap().unwrap();
        if final_detail.candidate_a.status == CandidateStatus::Failed
            && final_detail.candidate_b.status == CandidateStatus::Failed
        {
            break;
        }
    }

    assert_eq!(final_detail.candidate_a.status, CandidateStatus::Failed);
    assert_eq!(
        final_detail.candidate_a.error_kind,
        Some(ProviderErrorKind::DailyLimit)
    );

    let snap = orch
        .quota()
        .snapshot("proj-test", "gemini-3.8-flash-tts", None)
        .unwrap();
    assert_eq!(snap.state, QuotaState::LimitReached);
    assert_eq!(snap.daily_limit, Some(20));
    assert_eq!(snap.source, QuotaSource::LearnedFromError);

    // Security audit: raw SQLite file & DTOs must NEVER contain the canary key
    let db_bytes = std::fs::read(storage.db_path()).unwrap();
    let db_lossy = String::from_utf8_lossy(&db_bytes);
    assert!(
        !db_lossy.contains(canary_key),
        "Canary key leaked into SQLite database!"
    );
    let dto_json = serde_json::to_string(&final_detail).unwrap();
    assert!(
        !dto_json.contains(canary_key),
        "Canary key leaked into GenerationDetail DTO!"
    );
}
