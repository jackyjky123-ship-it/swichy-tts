use crate::audio::{analyze_audio, concat_chunks};
use crate::cache::compute_chunk_cache_key;
use crate::error::{redact_secrets, CoreError, ProviderError, ProviderErrorKind};
use crate::models::{
    ApiKeyRecord, CandidateSlot, CandidateStatus, CoreEvent, ExportFormat, GenerationDetail,
    GenerationRequest, Language, PreflightResult, ProviderId, VersionSpec,
};
use crate::providers::gemini::DEFAULT_GEMINI_MODEL;
use crate::providers::{SynthesizeChunkRequest, TtsProvider};
use crate::quota::QuotaService;
use crate::secrets::SecretManager;
use crate::storage::{ChunkRecord, NewCandidateRow, Storage};
use crate::text::{
    chunk_text, detect_script, propose_export_filename, validate_input, DEFAULT_EDGE_MAX_CHARS,
    DEFAULT_GEMINI_MAX_CHARS,
};
use chrono::Utc;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, Semaphore};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct Orchestrator {
    storage: Storage,
    secrets: SecretManager,
    quota: QuotaService,
    edge: Arc<dyn TtsProvider>,
    gemini: Arc<dyn TtsProvider>,
    edge_sem: Arc<Semaphore>,
    gemini_sem: Arc<Semaphore>,
    active_cancels: Arc<Mutex<HashMap<String, CancellationToken>>>,
    events_tx: broadcast::Sender<CoreEvent>,
}

impl Orchestrator {
    pub fn new(
        storage: Storage,
        secrets: SecretManager,
        edge: Arc<dyn TtsProvider>,
        gemini: Arc<dyn TtsProvider>,
    ) -> Self {
        let quota = QuotaService::new(storage.clone());
        let (events_tx, _) = broadcast::channel(256);
        Self {
            storage,
            secrets,
            quota,
            edge,
            gemini,
            edge_sem: Arc::new(Semaphore::new(1)),
            gemini_sem: Arc::new(Semaphore::new(1)),
            active_cancels: Arc::new(Mutex::new(HashMap::new())),
            events_tx,
        }
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<CoreEvent> {
        self.events_tx.subscribe()
    }

    pub fn quota(&self) -> &QuotaService {
        &self.quota
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    pub fn secrets(&self) -> &SecretManager {
        &self.secrets
    }

    pub fn edge_provider(&self) -> &Arc<dyn TtsProvider> {
        &self.edge
    }

    pub fn gemini_provider(&self) -> &Arc<dyn TtsProvider> {
        &self.gemini
    }

    fn resolve_key_context(
        &self,
        api_key_id: Option<&str>,
    ) -> Result<(Option<ApiKeyRecord>, Option<String>), CoreError> {
        let keys = self.storage.list_api_keys()?;
        let rec = if let Some(id) = api_key_id {
            keys.into_iter().find(|k| k.id == id)
        } else {
            keys.into_iter().next()
        };
        let Some(key_rec) = rec else {
            return Ok((None, None));
        };
        let secret = self.secrets.get_secret(&key_rec.keychain_ref).ok();
        Ok((Some(key_rec), secret))
    }

    pub fn preflight_generation(&self, req: &GenerationRequest) -> Result<PreflightResult, CoreError> {
        let settings = self.storage.load_settings()?;
        let trimmed = match validate_input(&req.text) {
            Ok(t) => t,
            Err(reason) => {
                return Ok(PreflightResult {
                    valid: false,
                    validation_error: Some(reason),
                    trimmed_text: String::new(),
                    char_count: 0,
                    detected_language: Language::English,
                    effective_language: Language::English,
                    mixed_script_notice: false,
                    chunk_count: 0,
                    cached_chunks_a: 0,
                    cached_chunks_b: 0,
                    gemini_requests_needed: 0,
                    gemini_remaining: None,
                    blocked_by_quota: false,
                    quota_snapshot: None,
                });
            }
        };

        let detected = detect_script(&trimmed);
        let effective = req.override_language.unwrap_or(detected);
        let mixed_script_notice = detected == Language::Mixed;

        let uses_gemini = req.version_a.provider == ProviderId::Gemini
            || req.version_b.provider == ProviderId::Gemini;
        let max_chars = if uses_gemini {
            DEFAULT_GEMINI_MAX_CHARS
        } else {
            DEFAULT_EDGE_MAX_CHARS
        };
        let chunks = chunk_text(&trimmed, max_chars, settings.strip_zwsp);

        let (key_rec, _) = self.resolve_key_context(req.api_key_id.as_deref())?;
        let active_model = key_rec
            .as_ref()
            .map(|k| k.model_id.clone())
            .unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string());

        let (cached_a, uncached_gemini_a) = self.count_cached(&chunks, &req.version_a, &active_model)?;
        let (cached_b, uncached_gemini_b) = self.count_cached(&chunks, &req.version_b, &active_model)?;

        let gemini_requests_needed = (uncached_gemini_a + uncached_gemini_b) as u32;

        let quota_snapshot = if let Some(ref k) = key_rec {
            Some(self.quota.snapshot(&k.project_label, &k.model_id, None)?)
        } else {
            None
        };

        let gemini_remaining = quota_snapshot.as_ref().and_then(|q| q.remaining);
        let blocked_by_quota = if gemini_requests_needed > 0 {
            match &quota_snapshot {
                Some(q) => match q.remaining {
                    Some(rem) => gemini_requests_needed > rem,
                    None => false,
                },
                None => true,
            }
        } else {
            false
        };

        Ok(PreflightResult {
            valid: true,
            validation_error: None,
            char_count: trimmed.chars().count(),
            trimmed_text: trimmed,
            detected_language: detected,
            effective_language: effective,
            mixed_script_notice,
            chunk_count: chunks.len(),
            cached_chunks_a: cached_a,
            cached_chunks_b: cached_b,
            gemini_requests_needed,
            gemini_remaining,
            blocked_by_quota,
            quota_snapshot,
        })
    }

    fn count_cached(
        &self,
        chunks: &[String],
        spec: &VersionSpec,
        default_gemini_model: &str,
    ) -> Result<(usize, usize), CoreError> {
        let model = match spec.provider {
            ProviderId::Edge => None,
            ProviderId::Gemini => Some(
                spec.model
                    .as_deref()
                    .filter(|m| !m.is_empty())
                    .unwrap_or(default_gemini_model),
            ),
        };
        let mut cached = 0usize;
        let mut uncached_gemini = 0usize;
        for ch in chunks {
            let key = compute_chunk_cache_key(
                spec.provider,
                model,
                &spec.voice_id,
                &spec.params,
                ch,
            );
            let hit = self
                .storage
                .find_cached_chunk_path(&key)?
                .map(|p| std::path::Path::new(&p).exists())
                .unwrap_or(false);
            if hit {
                cached += 1;
            } else if spec.provider == ProviderId::Gemini {
                uncached_gemini += 1;
            }
        }
        Ok((cached, uncached_gemini))
    }

    pub async fn start_generation(
        &self,
        req: GenerationRequest,
    ) -> Result<GenerationDetail, CoreError> {
        let pre = self.preflight_generation(&req)?;
        if !pre.valid {
            return Err(CoreError::Validation(
                pre.validation_error.unwrap_or_else(|| "Invalid text".into()),
            ));
        }
        if pre.blocked_by_quota {
            return Err(CoreError::QuotaReached);
        }

        let settings = self.storage.load_settings()?;
        let (key_rec, _) = self.resolve_key_context(req.api_key_id.as_deref())?;
        let active_model = key_rec
            .as_ref()
            .map(|k| k.model_id.clone())
            .unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string());

        let uses_gemini = req.version_a.provider == ProviderId::Gemini
            || req.version_b.provider == ProviderId::Gemini;
        let max_chars = if uses_gemini {
            DEFAULT_GEMINI_MAX_CHARS
        } else {
            DEFAULT_EDGE_MAX_CHARS
        };
        let chunks = chunk_text(&pre.trimmed_text, max_chars, settings.strip_zwsp);

        let gen_id = uuid::Uuid::new_v4().to_string();
        let cand_a_id = uuid::Uuid::new_v4().to_string();
        let cand_b_id = uuid::Uuid::new_v4().to_string();
        let text_hash = hex::encode(Sha256::digest(pre.trimmed_text.as_bytes()));
        let title = propose_export_filename(&pre.trimmed_text).replace('_', " ");

        let model_a = if req.version_a.provider == ProviderId::Gemini {
            Some(
                req.version_a
                    .model
                    .clone()
                    .unwrap_or_else(|| active_model.clone()),
            )
        } else {
            None
        };
        let model_b = if req.version_b.provider == ProviderId::Gemini {
            Some(
                req.version_b
                    .model
                    .clone()
                    .unwrap_or_else(|| active_model.clone()),
            )
        } else {
            None
        };

        let row_a = NewCandidateRow {
            id: cand_a_id.clone(),
            generation_id: gen_id.clone(),
            slot: CandidateSlot::A,
            provider: req.version_a.provider,
            model: model_a.clone(),
            voice_id: req.version_a.voice_id.clone(),
            voice_label: req.version_a.voice_label.clone(),
            params: req.version_a.params.clone(),
            total_chunks: chunks.len(),
        };
        let row_b = NewCandidateRow {
            id: cand_b_id.clone(),
            generation_id: gen_id.clone(),
            slot: CandidateSlot::B,
            provider: req.version_b.provider,
            model: model_b.clone(),
            voice_id: req.version_b.voice_id.clone(),
            voice_label: req.version_b.voice_label.clone(),
            params: req.version_b.params.clone(),
            total_chunks: chunks.len(),
        };

        self.storage.create_generation(
            &gen_id,
            &pre.trimmed_text,
            &text_hash,
            pre.detected_language,
            req.override_language,
            req.pair_strategy,
            &title,
            &row_a,
            &row_b,
        )?;

        let mut chunk_rows = Vec::with_capacity(chunks.len() * 2);
        for (idx, ch) in chunks.iter().enumerate() {
            chunk_rows.push(ChunkRecord {
                id: uuid::Uuid::new_v4().to_string(),
                candidate_id: cand_a_id.clone(),
                chunk_index: idx,
                text: ch.clone(),
                cache_key: compute_chunk_cache_key(
                    req.version_a.provider,
                    model_a.as_deref(),
                    &req.version_a.voice_id,
                    &req.version_a.params,
                    ch,
                ),
                audio_path: None,
                status: "pending".into(),
                requests_used: 0,
            });
            chunk_rows.push(ChunkRecord {
                id: uuid::Uuid::new_v4().to_string(),
                candidate_id: cand_b_id.clone(),
                chunk_index: idx,
                text: ch.clone(),
                cache_key: compute_chunk_cache_key(
                    req.version_b.provider,
                    model_b.as_deref(),
                    &req.version_b.voice_id,
                    &req.version_b.params,
                    ch,
                ),
                audio_path: None,
                status: "pending".into(),
                requests_used: 0,
            });
        }
        self.storage.insert_chunks(&chunk_rows)?;

        let token = CancellationToken::new();
        self.active_cancels
            .lock()
            .expect("cancel map")
            .insert(gen_id.clone(), token.clone());

        self.spawn_candidate_task(gen_id.clone(), cand_a_id, token.clone(), true);
        self.spawn_candidate_task(gen_id.clone(), cand_b_id, token, true);

        self.storage
            .get_generation(&gen_id)?
            .ok_or_else(|| CoreError::NotFound("Generation missing after create".into()))
    }

    pub fn cancel_generation(&self, generation_id: &str) {
        if let Some(tok) = self
            .active_cancels
            .lock()
            .expect("cancel map")
            .get(generation_id)
            .cloned()
        {
            tok.cancel();
        }
    }

    pub async fn retry_candidate(
        &self,
        generation_id: &str,
        slot: CandidateSlot,
        bypass_cache: bool,
    ) -> Result<GenerationDetail, CoreError> {
        let detail = self
            .storage
            .get_generation(generation_id)?
            .ok_or_else(|| CoreError::NotFound("Generation not found".into()))?;
        let cand = match slot {
            CandidateSlot::A => detail.candidate_a,
            CandidateSlot::B => detail.candidate_b,
        };
        let token = CancellationToken::new();
        self.active_cancels
            .lock()
            .expect("cancel map")
            .insert(generation_id.to_string(), token.clone());

        self.spawn_candidate_task(
            generation_id.to_string(),
            cand.id,
            token,
            !bypass_cache,
        );
        self.storage
            .get_generation(generation_id)?
            .ok_or_else(|| CoreError::NotFound("Generation not found".into()))
    }

    pub async fn resume_generation(&self, generation_id: &str) -> Result<GenerationDetail, CoreError> {
        let detail = self
            .storage
            .get_generation(generation_id)?
            .ok_or_else(|| CoreError::NotFound("Generation not found".into()))?;

        let token = CancellationToken::new();
        self.active_cancels
            .lock()
            .expect("cancel map")
            .insert(generation_id.to_string(), token.clone());

        for cand in [&detail.candidate_a, &detail.candidate_b] {
            if matches!(
                cand.status,
                CandidateStatus::Interrupted | CandidateStatus::Failed | CandidateStatus::Waiting
            ) {
                self.spawn_candidate_task(
                    generation_id.to_string(),
                    cand.id.clone(),
                    token.clone(),
                    true,
                );
            }
        }

        self.storage
            .get_generation(generation_id)?
            .ok_or_else(|| CoreError::NotFound("Generation not found".into()))
    }

    fn spawn_candidate_task(
        &self,
        generation_id: String,
        candidate_id: String,
        cancel: CancellationToken,
        use_cache: bool,
    ) {
        let orch = self.clone();
        tokio::spawn(async move {
            let _ = orch
                .run_candidate(&generation_id, &candidate_id, cancel, use_cache)
                .await;
        });
    }

    async fn run_candidate(
        &self,
        generation_id: &str,
        candidate_id: &str,
        cancel: CancellationToken,
        use_cache: bool,
    ) -> Result<(), CoreError> {
        let detail = self
            .storage
            .get_generation(generation_id)?
            .ok_or_else(|| CoreError::NotFound("Generation not found".into()))?;
        let cand = if detail.candidate_a.id == candidate_id {
            detail.candidate_a.clone()
        } else {
            detail.candidate_b.clone()
        };

        let mut chunks = self.storage.list_chunks(candidate_id)?;
        let total = chunks.len();
        let mut completed = chunks.iter().filter(|c| c.status == "done").count();
        self.storage
            .update_candidate_progress(candidate_id, CandidateStatus::Generating, completed)?;
        let _ = self.events_tx.send(CoreEvent::CandidateProgress {
            generation_id: generation_id.to_string(),
            slot: cand.slot,
            completed_chunks: completed,
            total_chunks: total,
        });

        let (key_rec, api_key) = self.resolve_key_context(None)?;
        let project_label = key_rec
            .as_ref()
            .map(|k| k.project_label.clone())
            .unwrap_or_else(|| "default".to_string());
        let active_model = cand
            .model
            .clone()
            .or_else(|| key_rec.as_ref().map(|k| k.model_id.clone()))
            .unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string());

        let ext = match cand.provider {
            ProviderId::Edge => "mp3",
            ProviderId::Gemini => "wav",
        };
        let export_fmt = match cand.provider {
            ProviderId::Edge => ExportFormat::Mp3,
            ProviderId::Gemini => ExportFormat::Wav,
        };

        let mut all_from_cache = use_cache;

        for ch in &mut chunks {
            if cancel.is_cancelled() {
                self.storage.update_candidate_failed(
                    candidate_id,
                    CandidateStatus::Cancelled,
                    "Cancelled by user.",
                    None,
                )?;
                return Ok(());
            }

            if ch.status == "done" {
                if let Some(ref p) = ch.audio_path {
                    if std::path::Path::new(p).exists() {
                        continue;
                    }
                }
            }

            if use_cache {
                if let Some(cached_path) = self.storage.find_cached_chunk_path(&ch.cache_key)? {
                    if std::path::Path::new(&cached_path).exists() {
                        ch.audio_path = Some(cached_path.clone());
                        ch.status = "done".into();
                        self.storage.update_chunk_done(&ch.id, &cached_path, 0)?;
                        completed += 1;
                        self.storage.update_candidate_progress(
                            candidate_id,
                            CandidateStatus::Generating,
                            completed,
                        )?;
                        let _ = self.events_tx.send(CoreEvent::CandidateProgress {
                            generation_id: generation_id.to_string(),
                            slot: cand.slot,
                            completed_chunks: completed,
                            total_chunks: total,
                        });
                        continue;
                    }
                }
            }

            all_from_cache = false;
            let chunk_out = self
                .storage
                .app_data_dir()
                .join("audio")
                .join("chunks")
                .join(format!("{}_{}.{}", candidate_id, ch.chunk_index, ext));

            let synth_req = SynthesizeChunkRequest {
                text: ch.text.clone(),
                voice_id: cand.voice_id.clone(),
                model: Some(active_model.clone()),
                params: cand.params.clone(),
                output_path: chunk_out.clone(),
                api_key: api_key.clone(),
            };

            let mut retried_empty = false;
            loop {
                if cancel.is_cancelled() {
                    self.storage.update_candidate_failed(
                        candidate_id,
                        CandidateStatus::Cancelled,
                        "Cancelled by user.",
                        None,
                    )?;
                    return Ok(());
                }

                // Count Gemini request when sent
                if cand.provider == ProviderId::Gemini {
                    self.quota.record_gemini_request_sent(
                        &project_label,
                        &active_model,
                        "sent",
                        ch.text.chars().count(),
                        None,
                    )?;
                    ch.requests_used += 1;
                    if let Ok(snap) = self.quota.snapshot(&project_label, &active_model, None) {
                        let _ = self.events_tx.send(CoreEvent::QuotaUpdated { snapshot: snap });
                    }
                } else {
                    self.quota
                        .record_edge_generation(ch.text.chars().count(), "sent")?;
                }

                let res = match cand.provider {
                    ProviderId::Edge => {
                        let _permit = self.edge_sem.acquire().await.expect("sem");
                        self.edge.synthesize_chunk(&synth_req).await
                    }
                    ProviderId::Gemini => {
                        let _permit = self.gemini_sem.acquire().await.expect("sem");
                        self.gemini.synthesize_chunk(&synth_req).await
                    }
                };

                match res {
                    Ok(_) => {
                        let path_str = chunk_out.to_string_lossy().to_string();
                        ch.audio_path = Some(path_str.clone());
                        ch.status = "done".into();
                        self.storage
                            .update_chunk_done(&ch.id, &path_str, ch.requests_used)?;
                        completed += 1;
                        self.storage.update_candidate_progress(
                            candidate_id,
                            CandidateStatus::Generating,
                            completed,
                        )?;
                        let _ = self.events_tx.send(CoreEvent::CandidateProgress {
                            generation_id: generation_id.to_string(),
                            slot: cand.slot,
                            completed_chunks: completed,
                            total_chunks: total,
                        });
                        break;
                    }
                    Err(err) if err.kind == ProviderErrorKind::EmptyAudio && !retried_empty => {
                        retried_empty = true;
                        continue;
                    }
                    Err(err) if err.kind == ProviderErrorKind::PerMinuteLimit => {
                        let wait_secs = err.retry_after_secs.unwrap_or(15).min(60);
                        for s in (1..=wait_secs).rev() {
                            if cancel.is_cancelled() {
                                self.storage.update_candidate_failed(
                                    candidate_id,
                                    CandidateStatus::Cancelled,
                                    "Cancelled by user.",
                                    None,
                                )?;
                                return Ok(());
                            }
                            let _ = self.events_tx.send(CoreEvent::CooldownTick {
                                generation_id: generation_id.to_string(),
                                slot: cand.slot,
                                seconds_remaining: s,
                            });
                            tokio::select! {
                                _ = cancel.cancelled() => {
                                    self.storage.update_candidate_failed(
                                        candidate_id,
                                        CandidateStatus::Cancelled,
                                        "Cancelled by user.",
                                        None,
                                    )?;
                                    return Ok(());
                                }
                                _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {}
                            }
                        }
                        continue;
                    }
                    Err(err) if err.kind == ProviderErrorKind::DailyLimit => {
                        self.quota.record_daily_limit_429(
                            &project_label,
                            &active_model,
                            err.learned_daily_limit,
                            Utc::now(),
                        )?;
                        if let Ok(snap) = self.quota.snapshot(&project_label, &active_model, None) {
                            let _ = self.events_tx.send(CoreEvent::QuotaUpdated { snapshot: snap });
                        }
                        self.fail_candidate(generation_id, candidate_id, cand.slot, &ch.id, &err)?;
                        return Ok(());
                    }
                    Err(err) => {
                        self.fail_candidate(generation_id, candidate_id, cand.slot, &ch.id, &err)?;
                        return Ok(());
                    }
                }
            }
        }

        // Concatenate chunks into final candidate file and compute audio metrics
        let chunk_paths: Vec<PathBuf> = chunks
            .iter()
            .filter_map(|c| c.audio_path.as_ref().map(PathBuf::from))
            .collect();

        let final_path = self
            .storage
            .app_data_dir()
            .join("audio")
            .join("candidates")
            .join(format!("{}.{}", candidate_id, ext));

        concat_chunks(&chunk_paths, export_fmt, &final_path)?;
        let metrics = analyze_audio(&final_path)?;
        let status = if all_from_cache {
            CandidateStatus::FromCache
        } else {
            CandidateStatus::Ready
        };
        let final_path_str = final_path.to_string_lossy().to_string();

        self.storage.update_candidate_ready(
            candidate_id,
            status,
            &final_path_str,
            metrics.duration_ms,
            metrics.rms_dbfs,
            metrics.level_match_gain_db,
            &metrics.peaks,
            completed,
        )?;

        if let Some(updated_gen) = self.storage.get_generation(generation_id)? {
            let view = match cand.slot {
                CandidateSlot::A => updated_gen.candidate_a,
                CandidateSlot::B => updated_gen.candidate_b,
            };
            let _ = self.events_tx.send(CoreEvent::CandidateReady {
                generation_id: generation_id.to_string(),
                candidate: view,
            });
        }

        Ok(())
    }

    fn fail_candidate(
        &self,
        generation_id: &str,
        candidate_id: &str,
        slot: CandidateSlot,
        chunk_id: &str,
        err: &ProviderError,
    ) -> Result<(), CoreError> {
        let known = self.secrets.known_secrets_for_redaction();
        let safe_msg = redact_secrets(&err.message, &known);
        let err_json = serde_json::to_string(err).unwrap_or_default();
        self.storage
            .update_chunk_failed(chunk_id, &redact_secrets(&err_json, &known))?;
        self.storage.update_candidate_failed(
            candidate_id,
            CandidateStatus::Failed,
            &safe_msg,
            Some(err.kind),
        )?;

        if let Some(updated_gen) = self.storage.get_generation(generation_id)? {
            let view = match slot {
                CandidateSlot::A => updated_gen.candidate_a,
                CandidateSlot::B => updated_gen.candidate_b,
            };
            let _ = self.events_tx.send(CoreEvent::CandidateFailed {
                generation_id: generation_id.to_string(),
                candidate: view,
            });
        }
        Ok(())
    }
}
