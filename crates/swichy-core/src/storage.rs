use crate::error::CoreError;
use crate::models::{
    ApiKeyRecord, AppSettings, CandidateSlot, CandidateStatus, CandidateView, ExportFormat,
    GenerationDetail, GenerationSummary, Language, PairStrategy, ProviderId, QuotaSource,
    VoiceParams,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
    app_data_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct NewCandidateRow {
    pub id: String,
    pub generation_id: String,
    pub slot: CandidateSlot,
    pub provider: ProviderId,
    pub model: Option<String>,
    pub voice_id: String,
    pub voice_label: String,
    pub params: VoiceParams,
    pub total_chunks: usize,
}

#[derive(Debug, Clone)]
pub struct ChunkRecord {
    pub id: String,
    pub candidate_id: String,
    pub chunk_index: usize,
    pub text: String,
    pub cache_key: String,
    pub audio_path: Option<String>,
    pub status: String,
    pub requests_used: u32,
}

impl Storage {
    pub fn open(app_data_dir: impl AsRef<Path>) -> Result<Self, CoreError> {
        let dir = app_data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&dir)?;
        std::fs::create_dir_all(dir.join("audio").join("chunks"))?;
        std::fs::create_dir_all(dir.join("audio").join("candidates"))?;

        let db_path = dir.join("swichy.sqlite");
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )?;

        let storage = Self {
            conn: Arc::new(Mutex::new(conn)),
            app_data_dir: dir,
        };
        storage.migrate()?;
        Ok(storage)
    }

    pub fn app_data_dir(&self) -> &Path {
        &self.app_data_dir
    }

    pub fn db_path(&self) -> PathBuf {
        self.app_data_dir.join("swichy.sqlite")
    }

    fn migrate(&self) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS api_keys (
                id TEXT PRIMARY KEY,
                provider TEXT NOT NULL,
                nickname TEXT NOT NULL,
                project_label TEXT NOT NULL,
                keychain_ref TEXT NOT NULL,
                masked_preview TEXT NOT NULL,
                model_id TEXT NOT NULL,
                lite_khmer_verified INTEGER NOT NULL DEFAULT 0,
                last_tested_at TEXT,
                last_test_ok INTEGER,
                last_test_message TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS quota_limits (
                project_label TEXT NOT NULL,
                model TEXT NOT NULL,
                daily_limit INTEGER NOT NULL,
                source TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (project_label, model)
            );

            CREATE TABLE IF NOT EXISTS usage_events (
                id TEXT PRIMARY KEY,
                utc_timestamp TEXT NOT NULL,
                provider TEXT NOT NULL,
                project_label TEXT NOT NULL,
                model TEXT NOT NULL,
                outcome TEXT NOT NULL,
                request_count INTEGER NOT NULL,
                input_chars INTEGER NOT NULL,
                error_code TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_usage_events_ts ON usage_events(utc_timestamp);
            CREATE INDEX IF NOT EXISTS idx_usage_events_proj_model ON usage_events(project_label, model);

            CREATE TABLE IF NOT EXISTS generations (
                id TEXT PRIMARY KEY,
                text TEXT NOT NULL,
                text_hash TEXT NOT NULL,
                detected_lang TEXT NOT NULL,
                override_lang TEXT,
                pair_strategy TEXT NOT NULL,
                chosen_slot TEXT,
                title TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_generations_created ON generations(created_at DESC);

            CREATE TABLE IF NOT EXISTS candidates (
                id TEXT PRIMARY KEY,
                generation_id TEXT NOT NULL REFERENCES generations(id) ON DELETE CASCADE,
                slot TEXT NOT NULL,
                provider TEXT NOT NULL,
                model TEXT,
                voice_id TEXT NOT NULL,
                voice_label TEXT NOT NULL,
                params_json TEXT NOT NULL,
                status TEXT NOT NULL,
                completed_chunks INTEGER NOT NULL DEFAULT 0,
                total_chunks INTEGER NOT NULL DEFAULT 0,
                audio_path TEXT,
                duration_ms INTEGER,
                rms_dbfs REAL,
                level_match_gain_db REAL,
                peaks_json TEXT NOT NULL DEFAULT '[]',
                error_message TEXT,
                error_kind TEXT,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_candidates_gen ON candidates(generation_id);

            CREATE TABLE IF NOT EXISTS chunks (
                id TEXT PRIMARY KEY,
                candidate_id TEXT NOT NULL REFERENCES candidates(id) ON DELETE CASCADE,
                chunk_index INTEGER NOT NULL,
                text TEXT NOT NULL,
                cache_key TEXT NOT NULL,
                audio_path TEXT,
                status TEXT NOT NULL,
                requests_used INTEGER NOT NULL DEFAULT 0,
                error_json TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_chunks_candidate ON chunks(candidate_id, chunk_index);
            CREATE INDEX IF NOT EXISTS idx_chunks_cache_key ON chunks(cache_key);

            CREATE TABLE IF NOT EXISTS exports (
                id TEXT PRIMARY KEY,
                candidate_id TEXT NOT NULL REFERENCES candidates(id) ON DELETE CASCADE,
                format TEXT NOT NULL,
                path TEXT NOT NULL,
                exported_at TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    /// Marks any candidates left in `waiting` or `generating` from a previous session as `interrupted`.
    pub fn recover_interrupted_jobs(&self) -> Result<usize, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let now = Utc::now().to_rfc3339();
        let count = conn.execute(
            "UPDATE candidates SET status = 'interrupted', updated_at = ?1
             WHERE status IN ('waiting', 'generating')",
            params![now],
        )?;
        Ok(count)
    }

    pub fn load_settings(&self) -> Result<AppSettings, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'app_settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let json = serde_json::to_string(settings).expect("serialize settings");
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES ('app_settings', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![json, now],
        )?;
        Ok(())
    }

    pub fn list_api_keys(&self) -> Result<Vec<ApiKeyRecord>, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let mut stmt = conn.prepare(
            "SELECT id, provider, nickname, project_label, keychain_ref, masked_preview,
                    model_id, lite_khmer_verified, last_tested_at, last_test_ok, last_test_message, created_at
             FROM api_keys ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let provider_str: String = row.get(1)?;
            let provider: ProviderId = serde_json::from_str(&format!("\"{provider_str}\""))
                .unwrap_or(ProviderId::Gemini);
            let verified_int: i64 = row.get(7)?;
            let test_ok_int: Option<i64> = row.get(9)?;
            Ok(ApiKeyRecord {
                id: row.get(0)?,
                provider,
                nickname: row.get(2)?,
                project_label: row.get(3)?,
                keychain_ref: row.get(4)?,
                masked_preview: row.get(5)?,
                model_id: row.get(6)?,
                lite_khmer_verified: verified_int != 0,
                last_tested_at: row.get(8)?,
                last_test_ok: test_ok_int.map(|v| v != 0),
                last_test_message: row.get(10)?,
                created_at: row.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_api_key(&self, id: &str) -> Result<Option<ApiKeyRecord>, CoreError> {
        Ok(self.list_api_keys()?.into_iter().find(|k| k.id == id))
    }

    pub fn upsert_api_key(&self, rec: &ApiKeyRecord) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let provider = match rec.provider {
            ProviderId::Edge => "edge",
            ProviderId::Gemini => "gemini",
        };
        conn.execute(
            "INSERT INTO api_keys (id, provider, nickname, project_label, keychain_ref, masked_preview, model_id, lite_khmer_verified, last_tested_at, last_test_ok, last_test_message, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                nickname = excluded.nickname,
                project_label = excluded.project_label,
                masked_preview = excluded.masked_preview,
                model_id = excluded.model_id,
                lite_khmer_verified = excluded.lite_khmer_verified,
                last_tested_at = excluded.last_tested_at,
                last_test_ok = excluded.last_test_ok,
                last_test_message = excluded.last_test_message",
            params![
                rec.id,
                provider,
                rec.nickname,
                rec.project_label,
                rec.keychain_ref,
                rec.masked_preview,
                rec.model_id,
                if rec.lite_khmer_verified { 1 } else { 0 },
                rec.last_tested_at,
                rec.last_test_ok.map(|b| if b { 1 } else { 0 }),
                rec.last_test_message,
                rec.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn delete_api_key(&self, id: &str) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        conn.execute("DELETE FROM api_keys WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_quota_limit(
        &self,
        project_label: &str,
        model: &str,
        daily_limit: u32,
        source: QuotaSource,
    ) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let src = match source {
            QuotaSource::UserSet => "user_set",
            QuotaSource::LearnedFromError => "learned_from_error",
            QuotaSource::Unknown => "unknown",
        };
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO quota_limits (project_label, model, daily_limit, source, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(project_label, model) DO UPDATE SET
                daily_limit = excluded.daily_limit,
                source = excluded.source,
                updated_at = excluded.updated_at",
            params![project_label, model, daily_limit as i64, src, now],
        )?;
        Ok(())
    }

    pub fn get_quota_limit(
        &self,
        project_label: &str,
        model: &str,
    ) -> Result<Option<(u32, QuotaSource)>, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let row: Option<(i64, String)> = conn
            .query_row(
                "SELECT daily_limit, source FROM quota_limits WHERE project_label = ?1 AND model = ?2",
                params![project_label, model],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row.map(|(limit, src)| {
            let source = match src.as_str() {
                "user_set" => QuotaSource::UserSet,
                "learned_from_error" => QuotaSource::LearnedFromError,
                _ => QuotaSource::Unknown,
            };
            (limit.max(0) as u32, source)
        }))
    }

    pub fn insert_usage_event(
        &self,
        utc_timestamp: &str,
        provider: ProviderId,
        project_label: &str,
        model: &str,
        outcome: &str,
        request_count: i64,
        input_chars: usize,
        error_code: Option<&str>,
    ) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let id = uuid::Uuid::new_v4().to_string();
        let prov = match provider {
            ProviderId::Edge => "edge",
            ProviderId::Gemini => "gemini",
        };
        conn.execute(
            "INSERT INTO usage_events (id, utc_timestamp, provider, project_label, model, outcome, request_count, input_chars, error_code)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                utc_timestamp,
                prov,
                project_label,
                model,
                outcome,
                request_count,
                input_chars as i64,
                error_code
            ],
        )?;
        Ok(())
    }

    pub fn list_usage_events_since(&self, since_utc: &str) -> Result<Vec<(String, String, String, String, i64)>, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let mut stmt = conn.prepare(
            "SELECT utc_timestamp, provider, project_label, model, request_count
             FROM usage_events
             WHERE utc_timestamp >= ?1",
        )?;
        let rows = stmt.query_map(params![since_utc], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn create_generation(
        &self,
        id: &str,
        text: &str,
        text_hash: &str,
        detected_lang: Language,
        override_lang: Option<Language>,
        pair_strategy: PairStrategy,
        title: &str,
        cand_a: &NewCandidateRow,
        cand_b: &NewCandidateRow,
    ) -> Result<(), CoreError> {
        let mut conn = self.conn.lock().expect("db mutex");
        let tx = conn.transaction()?;
        let now = Utc::now().to_rfc3339();
        let det_json = serde_json::to_string(&detected_lang).unwrap();
        let ov_json = override_lang.map(|l| serde_json::to_string(&l).unwrap());
        let strat_json = serde_json::to_string(&pair_strategy).unwrap();

        tx.execute(
            "INSERT INTO generations (id, text, text_hash, detected_lang, override_lang, pair_strategy, chosen_slot, title, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8)",
            params![id, text, text_hash, det_json, ov_json, strat_json, title, now],
        )?;

        for c in [cand_a, cand_b] {
            let prov = serde_json::to_string(&c.provider).unwrap();
            let params_json = serde_json::to_string(&c.params).unwrap();
            tx.execute(
                "INSERT INTO candidates (id, generation_id, slot, provider, model, voice_id, voice_label, params_json, status, completed_chunks, total_chunks, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'waiting', 0, ?9, ?10)",
                params![
                    c.id,
                    c.generation_id,
                    c.slot.as_str(),
                    prov,
                    c.model,
                    c.voice_id,
                    c.voice_label,
                    params_json,
                    c.total_chunks as i64,
                    now
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn insert_chunks(&self, chunks: &[ChunkRecord]) -> Result<(), CoreError> {
        let mut conn = self.conn.lock().expect("db mutex");
        let tx = conn.transaction()?;
        for ch in chunks {
            tx.execute(
                "INSERT INTO chunks (id, candidate_id, chunk_index, text, cache_key, audio_path, status, requests_used)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    ch.id,
                    ch.candidate_id,
                    ch.chunk_index as i64,
                    ch.text,
                    ch.cache_key,
                    ch.audio_path,
                    ch.status,
                    ch.requests_used as i64
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_chunks(&self, candidate_id: &str) -> Result<Vec<ChunkRecord>, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let mut stmt = conn.prepare(
            "SELECT id, candidate_id, chunk_index, text, cache_key, audio_path, status, requests_used
             FROM chunks WHERE candidate_id = ?1 ORDER BY chunk_index ASC",
        )?;
        let rows = stmt.query_map(params![candidate_id], |r| {
            let idx: i64 = r.get(2)?;
            let reqs: i64 = r.get(7)?;
            Ok(ChunkRecord {
                id: r.get(0)?,
                candidate_id: r.get(1)?,
                chunk_index: idx as usize,
                text: r.get(3)?,
                cache_key: r.get(4)?,
                audio_path: r.get(5)?,
                status: r.get(6)?,
                requests_used: reqs as u32,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn update_chunk_done(
        &self,
        chunk_id: &str,
        audio_path: &str,
        requests_used: u32,
    ) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        conn.execute(
            "UPDATE chunks SET status = 'done', audio_path = ?2, requests_used = ?3, error_json = NULL WHERE id = ?1",
            params![chunk_id, audio_path, requests_used as i64],
        )?;
        Ok(())
    }

    pub fn update_chunk_failed(&self, chunk_id: &str, error_json: &str) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        conn.execute(
            "UPDATE chunks SET status = 'failed', error_json = ?2 WHERE id = ?1",
            params![chunk_id, error_json],
        )?;
        Ok(())
    }

    pub fn find_cached_chunk_path(&self, cache_key: &str) -> Result<Option<String>, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let path: Option<String> = conn
            .query_row(
                "SELECT audio_path FROM chunks WHERE cache_key = ?1 AND status = 'done' AND audio_path IS NOT NULL LIMIT 1",
                params![cache_key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(path)
    }

    pub fn update_candidate_progress(
        &self,
        candidate_id: &str,
        status: CandidateStatus,
        completed_chunks: usize,
    ) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let st = match status {
            CandidateStatus::Waiting => "waiting",
            CandidateStatus::Generating => "generating",
            CandidateStatus::Ready => "ready",
            CandidateStatus::FromCache => "from_cache",
            CandidateStatus::Failed => "failed",
            CandidateStatus::Interrupted => "interrupted",
            CandidateStatus::Cancelled => "cancelled",
        };
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE candidates SET status = ?2, completed_chunks = ?3, updated_at = ?4 WHERE id = ?1",
            params![candidate_id, st, completed_chunks as i64, now],
        )?;
        Ok(())
    }

    pub fn update_candidate_ready(
        &self,
        candidate_id: &str,
        status: CandidateStatus,
        audio_path: &str,
        duration_ms: u64,
        rms_dbfs: f32,
        level_match_gain_db: f32,
        peaks: &[f32],
        completed_chunks: usize,
    ) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let st = match status {
            CandidateStatus::FromCache => "from_cache",
            _ => "ready",
        };
        let peaks_json = serde_json::to_string(peaks).unwrap_or_else(|_| "[]".to_string());
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE candidates SET status = ?2, audio_path = ?3, duration_ms = ?4, rms_dbfs = ?5,
                    level_match_gain_db = ?6, peaks_json = ?7, completed_chunks = ?8,
                    error_message = NULL, error_kind = NULL, updated_at = ?9
             WHERE id = ?1",
            params![
                candidate_id,
                st,
                audio_path,
                duration_ms as i64,
                rms_dbfs as f64,
                level_match_gain_db as f64,
                peaks_json,
                completed_chunks as i64,
                now
            ],
        )?;
        Ok(())
    }

    pub fn update_candidate_failed(
        &self,
        candidate_id: &str,
        status: CandidateStatus,
        error_message: &str,
        error_kind: Option<crate::error::ProviderErrorKind>,
    ) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let st = match status {
            CandidateStatus::Cancelled => "cancelled",
            CandidateStatus::Interrupted => "interrupted",
            _ => "failed",
        };
        let kind_json = error_kind.map(|k| serde_json::to_string(&k).unwrap());
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE candidates SET status = ?2, error_message = ?3, error_kind = ?4, updated_at = ?5 WHERE id = ?1",
            params![candidate_id, st, error_message, kind_json, now],
        )?;
        Ok(())
    }

    pub fn choose_candidate(&self, generation_id: &str, slot: CandidateSlot) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        conn.execute(
            "UPDATE generations SET chosen_slot = ?2 WHERE id = ?1",
            params![generation_id, slot.as_str()],
        )?;
        Ok(())
    }

    pub fn record_export(
        &self,
        candidate_id: &str,
        format: ExportFormat,
        path: &str,
    ) -> Result<(), CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let id = uuid::Uuid::new_v4().to_string();
        let fmt = match format {
            ExportFormat::Mp3 => "mp3",
            ExportFormat::Wav => "wav",
        };
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO exports (id, candidate_id, format, path, exported_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, candidate_id, fmt, path, now],
        )?;
        Ok(())
    }

    pub fn get_generation(&self, generation_id: &str) -> Result<Option<GenerationDetail>, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let gen_row: Option<(String, String, String, Option<String>, String, Option<String>, String, String)> = conn
            .query_row(
                "SELECT id, text, detected_lang, override_lang, pair_strategy, chosen_slot, title, created_at
                 FROM generations WHERE id = ?1",
                params![generation_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                },
            )
            .optional()?;

        let Some((id, text, det_s, ov_s, strat_s, chosen_s, title, created_at)) = gen_row else {
            return Ok(None);
        };

        let mut stmt = conn.prepare(
            "SELECT id, generation_id, slot, provider, model, voice_id, voice_label, params_json,
                    status, completed_chunks, total_chunks, audio_path, duration_ms, rms_dbfs,
                    level_match_gain_db, peaks_json, error_message, error_kind
             FROM candidates WHERE generation_id = ?1 ORDER BY slot ASC",
        )?;

        let cands = stmt
            .query_map(params![&id], |r| {
                let slot_s: String = r.get(2)?;
                let prov_s: String = r.get(3)?;
                let params_s: String = r.get(7)?;
                let status_s: String = r.get(8)?;
                let completed: i64 = r.get(9)?;
                let total: i64 = r.get(10)?;
                let dur: Option<i64> = r.get(12)?;
                let rms: Option<f64> = r.get(13)?;
                let gain: Option<f64> = r.get(14)?;
                let peaks_s: String = r.get(15)?;
                let err_kind_s: Option<String> = r.get(17)?;

                let status_clean = status_s.trim_matches('"');
                let status = serde_json::from_str(&format!("\"{status_clean}\""))
                    .unwrap_or(CandidateStatus::Waiting);
                let prov_clean = prov_s.trim_matches('"');
                let provider = serde_json::from_str(&format!("\"{prov_clean}\""))
                    .unwrap_or(ProviderId::Edge);

                Ok(CandidateView {
                    id: r.get(0)?,
                    generation_id: r.get(1)?,
                    slot: if slot_s == "B" { CandidateSlot::B } else { CandidateSlot::A },
                    provider,
                    model: r.get(4)?,
                    voice_id: r.get(5)?,
                    voice_label: r.get(6)?,
                    params: serde_json::from_str(&params_s).unwrap_or_default(),
                    status,
                    completed_chunks: completed as usize,
                    total_chunks: total as usize,
                    audio_path: r.get(11)?,
                    duration_ms: dur.map(|d| d as u64),
                    rms_dbfs: rms.map(|v| v as f32),
                    level_match_gain_db: gain.map(|v| v as f32),
                    peaks: serde_json::from_str(&peaks_s).unwrap_or_default(),
                    error_message: r.get(16)?,
                    error_kind: err_kind_s.and_then(|s| serde_json::from_str(&s).ok()),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        if cands.len() < 2 {
            return Ok(None);
        }
        let mut iter = cands.into_iter();
        let a = iter.next().unwrap();
        let b = iter.next().unwrap();

        Ok(Some(GenerationDetail {
            id,
            text,
            detected_language: serde_json::from_str(&det_s).unwrap_or(Language::English),
            override_language: ov_s.and_then(|s| serde_json::from_str(&s).ok()),
            pair_strategy: serde_json::from_str(&strat_s).unwrap_or(PairStrategy::TwoEdgeVoices),
            chosen_slot: chosen_s.map(|s| if s == "B" { CandidateSlot::B } else { CandidateSlot::A }),
            title,
            created_at,
            candidate_a: a,
            candidate_b: b,
        }))
    }

    pub fn list_history(&self, limit: usize) -> Result<Vec<GenerationSummary>, CoreError> {
        let conn = self.conn.lock().expect("db mutex");
        let mut stmt = conn.prepare(
            "SELECT g.id, g.title, g.detected_lang, g.pair_strategy, g.chosen_slot, g.created_at,
                    EXISTS(SELECT 1 FROM candidates c WHERE c.generation_id = g.id AND c.status = 'interrupted')
             FROM generations g
             ORDER BY g.created_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let det_s: String = r.get(2)?;
            let strat_s: String = r.get(3)?;
            let chosen_s: Option<String> = r.get(4)?;
            let interrupted: i64 = r.get(6)?;
            Ok(GenerationSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                detected_language: serde_json::from_str(&det_s).unwrap_or(Language::English),
                pair_strategy: serde_json::from_str(&strat_s).unwrap_or(PairStrategy::TwoEdgeVoices),
                chosen_slot: chosen_s.map(|s| if s == "B" { CandidateSlot::B } else { CandidateSlot::A }),
                has_interrupted: interrupted != 0,
                created_at: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_generation(&self, generation_id: &str) -> Result<(), CoreError> {
        let paths: Vec<String> = {
            let conn = self.conn.lock().expect("db mutex");
            let mut stmt = conn.prepare(
                "SELECT audio_path FROM candidates WHERE generation_id = ?1 AND audio_path IS NOT NULL",
            )?;
            let c_paths = stmt
                .query_map(params![generation_id], |r| r.get::<_, String>(0))?
                .filter_map(|r| r.ok())
                .collect::<Vec<_>>();
            conn.execute("DELETE FROM generations WHERE id = ?1", params![generation_id])?;
            c_paths
        };
        for p in paths {
            let _ = std::fs::remove_file(p);
        }
        Ok(())
    }

    /// Purge unchosen candidate audio files older than `retention_days`. Never deletes user exports.
    pub fn purge_expired_history(&self, retention_days: u32) -> Result<usize, CoreError> {
        let cutoff = (Utc::now() - chrono::Duration::days(retention_days as i64)).to_rfc3339();
        let paths: Vec<(String, String)> = {
            let conn = self.conn.lock().expect("db mutex");
            let mut stmt = conn.prepare(
                "SELECT c.id, c.audio_path FROM candidates c
                 JOIN generations g ON g.id = c.generation_id
                 WHERE g.created_at < ?1
                   AND (g.chosen_slot IS NULL OR g.chosen_slot != c.slot)
                   AND c.audio_path IS NOT NULL",
            )?;
            let rows = stmt
                .query_map(params![cutoff], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .filter_map(|r| r.ok())
                .collect::<Vec<_>>();
            for (cid, _) in &rows {
                conn.execute(
                    "UPDATE candidates SET audio_path = NULL WHERE id = ?1",
                    params![cid],
                )?;
            }
            rows
        };
        let mut removed = 0usize;
        for (_, path) in paths {
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn recovers_interrupted_jobs_and_preserves_done_chunks() {
        let dir = tempdir().unwrap();
        let store = Storage::open(dir.path()).unwrap();
        let gen_id = "g1";
        let cand_a = NewCandidateRow {
            id: "ca".into(),
            generation_id: gen_id.into(),
            slot: CandidateSlot::A,
            provider: ProviderId::Edge,
            model: None,
            voice_id: "km-KH-SreymomNeural".into(),
            voice_label: "Sreymom".into(),
            params: VoiceParams::default(),
            total_chunks: 2,
        };
        let cand_b = NewCandidateRow {
            id: "cb".into(),
            generation_id: gen_id.into(),
            slot: CandidateSlot::B,
            provider: ProviderId::Gemini,
            model: Some("gemini-3.8-flash-tts".into()),
            voice_id: "Kore".into(),
            voice_label: "Kore".into(),
            params: VoiceParams::default(),
            total_chunks: 2,
        };
        store
            .create_generation(
                gen_id,
                "សួស្តី។ កម្ពុជា។",
                "hash",
                Language::Khmer,
                None,
                PairStrategy::EdgeVsGemini,
                "សួស្តី",
                &cand_a,
                &cand_b,
            )
            .unwrap();
        store
            .update_candidate_progress("ca", CandidateStatus::Generating, 1)
            .unwrap();
        store
            .insert_chunks(&[
                ChunkRecord {
                    id: "c1".into(),
                    candidate_id: "ca".into(),
                    chunk_index: 0,
                    text: "សួស្តី។".into(),
                    cache_key: "k1".into(),
                    audio_path: Some("/tmp/c1.mp3".into()),
                    status: "done".into(),
                    requests_used: 0,
                },
                ChunkRecord {
                    id: "c2".into(),
                    candidate_id: "ca".into(),
                    chunk_index: 1,
                    text: "កម្ពុជា។".into(),
                    cache_key: "k2".into(),
                    audio_path: None,
                    status: "pending".into(),
                    requests_used: 0,
                },
            ])
            .unwrap();

        let recovered = store.recover_interrupted_jobs().unwrap();
        assert_eq!(recovered, 2);
        let detail = store.get_generation(gen_id).unwrap().unwrap();
        assert_eq!(detail.candidate_a.status, CandidateStatus::Interrupted);
        assert_eq!(detail.candidate_b.status, CandidateStatus::Interrupted);
        let chunks = store.list_chunks("ca").unwrap();
        assert_eq!(chunks[0].status, "done");
        assert_eq!(chunks[1].status, "pending");
    }
}
