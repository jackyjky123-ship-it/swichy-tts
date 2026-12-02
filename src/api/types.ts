export type Language = "khmer" | "english" | "mixed";
export type ProviderId = "edge" | "gemini";
export type PairStrategy =
  | "edge_vs_gemini"
  | "two_edge_voices"
  | "edge_two_paces"
  | "two_gemini";
export type CandidateSlot = "a" | "b";
export type CandidateStatus =
  | "waiting"
  | "generating"
  | "ready"
  | "from_cache"
  | "failed"
  | "interrupted"
  | "cancelled";
export type ExportFormat = "mp3" | "wav";
export type QuotaState = "under_limit" | "limit_not_set" | "limit_reached";
export type QuotaSource = "user_set" | "learned_from_error" | "unknown";

export interface VoiceInfo {
  id: string;
  name: string;
  locale: string;
  gender: string;
  provider: ProviderId;
}

export interface VoiceParams {
  rate?: string;
  pitch?: string;
  volume?: string;
  style?: string;
}

export interface VersionSpec {
  provider: ProviderId;
  model?: string;
  voice_id: string;
  voice_label: string;
  params: VoiceParams;
}

export interface GenerationRequest {
  text: string;
  override_language?: Language | null;
  pair_strategy: PairStrategy;
  version_a: VersionSpec;
  version_b: VersionSpec;
  api_key_id?: string | null;
}

export interface QuotaSnapshot {
  project_label: string;
  model: string;
  used_today: number;
  daily_limit: number | null;
  source: QuotaSource;
  state: QuotaState;
  is_low: boolean;
  remaining: number | null;
  reset_utc: string;
  reset_in_seconds: number;
  reset_local_hhmm: string;
  edge_generated_today: number;
  cooldown_seconds: number | null;
}

export interface PreflightResult {
  valid: boolean;
  validation_error: string | null;
  trimmed_text: string;
  char_count: number;
  detected_language: Language;
  effective_language: Language;
  mixed_script_notice: boolean;
  chunk_count: number;
  cached_chunks_a: number;
  cached_chunks_b: number;
  gemini_requests_needed: number;
  gemini_remaining: number | null;
  blocked_by_quota: boolean;
  quota_snapshot: QuotaSnapshot | null;
}

export interface CandidateView {
  id: string;
  generation_id: string;
  slot: CandidateSlot;
  provider: ProviderId;
  model: string | null;
  voice_id: string;
  voice_label: string;
  params: VoiceParams;
  status: CandidateStatus;
  completed_chunks: number;
  total_chunks: number;
  audio_path: string | null;
  duration_ms: number | null;
  rms_dbfs: number | null;
  level_match_gain_db: number | null;
  peaks: number[];
  error_message: string | null;
  error_kind: string | null;
}

export interface GenerationDetail {
  id: string;
  text: string;
  detected_language: Language;
  override_language: Language | null;
  pair_strategy: PairStrategy;
  chosen_slot: CandidateSlot | null;
  title: string;
  created_at: string;
  candidate_a: CandidateView;
  candidate_b: CandidateView;
}

export interface GenerationSummary {
  id: string;
  title: string;
  detected_language: Language;
  pair_strategy: PairStrategy;
  chosen_slot: CandidateSlot | null;
  has_interrupted: boolean;
  created_at: string;
}

export interface ApiKeyRecord {
  id: string;
  provider: ProviderId;
  nickname: string;
  project_label: string;
  keychain_ref: string;
  masked_preview: string;
  model_id: string;
  lite_khmer_verified: boolean;
  last_tested_at: string | null;
  last_test_ok: boolean | null;
  last_test_message: string | null;
  created_at: string;
}

export interface AppSettings {
  ui_language: string;
  default_pair_strategy: PairStrategy;
  retention_days: number;
  first_run_completed: boolean;
  level_match_enabled: boolean;
  strip_zwsp: boolean;
  helper_manifest_url: string;
}

export interface HealthStatus {
  ok: boolean;
  helper_version: string | null;
  edge_tts_version: string | null;
  message: string;
}

export interface BootstrapState {
  settings: AppSettings;
  edge_health: HealthStatus;
  keys: ApiKeyRecord[];
  quota: QuotaSnapshot | null;
  history: GenerationSummary[];
  secret_mode: "os_keychain" | "session_only" | "password_vault";
}

export type CoreEvent =
  | {
      type: "candidate_progress";
      generation_id: string;
      slot: CandidateSlot;
      completed_chunks: number;
      total_chunks: number;
    }
  | { type: "candidate_ready"; generation_id: string; candidate: CandidateView }
  | { type: "candidate_failed"; generation_id: string; candidate: CandidateView }
  | { type: "quota_updated"; snapshot: QuotaSnapshot }
  | {
      type: "cooldown_tick";
      generation_id: string;
      slot: CandidateSlot;
      seconds_remaining: number;
    };
