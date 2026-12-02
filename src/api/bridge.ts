import type {
  ApiKeyRecord,
  AppSettings,
  BootstrapState,
  CandidateSlot,
  CoreEvent,
  ExportFormat,
  GenerationDetail,
  GenerationRequest,
  GenerationSummary,
  HealthStatus,
  PreflightResult,
  QuotaSnapshot,
  VoiceInfo,
} from "./types";

export interface SwichyBridge {
  getBootstrapState(): Promise<BootstrapState>;
  updateSettings(settings: AppSettings): Promise<void>;
  checkEdgeHealth(): Promise<HealthStatus>;
  listVoices(): Promise<VoiceInfo[]>;
  setSecretModeSession(): Promise<void>;
  unlockPasswordVault(password: string): Promise<void>;
  saveApiKey(input: {
    nickname: string;
    project_label: string;
    model_id: string;
    raw_key: string;
  }): Promise<{ key: ApiKeyRecord; keychain_unavailable: boolean; message: string | null }>;
  testApiKey(keyId: string, khmerCheck?: boolean): Promise<ApiKeyRecord>;
  deleteApiKey(keyId: string): Promise<void>;
  setDailyLimit(projectLabel: string, model: string, limit: number): Promise<QuotaSnapshot>;
  setUsedCount(projectLabel: string, model: string, used: number): Promise<QuotaSnapshot>;
  preflightGeneration(request: GenerationRequest): Promise<PreflightResult>;
  startGeneration(request: GenerationRequest): Promise<GenerationDetail>;
  cancelGeneration(generationId: string): Promise<void>;
  retryCandidate(generationId: string, slot: CandidateSlot, bypassCache?: boolean): Promise<GenerationDetail>;
  resumeGeneration(generationId: string): Promise<GenerationDetail>;
  chooseCandidate(generationId: string, slot: CandidateSlot): Promise<void>;
  listHistory(): Promise<GenerationSummary[]>;
  loadGeneration(generationId: string): Promise<GenerationDetail | null>;
  deleteGeneration(generationId: string): Promise<void>;
  proposeFilename(text: string): Promise<string>;
  exportCandidate(
    generationId: string,
    slot: CandidateSlot,
    format: ExportFormat,
    targetPath: string,
    overwrite?: boolean
  ): Promise<string>;
  readAudioBase64(audioPath: string): Promise<string>;
  revealInFolder(path: string): Promise<void>;
  copyDiagnostics(): Promise<string>;
  openSaveDialog(defaultName: string, format: ExportFormat): Promise<string | null>;
  openExternalUrl(url: string): Promise<void>;
  onCoreEvent(cb: (ev: CoreEvent) => void): Promise<() => void>;
}

const isTauri = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function createTauriBridge(): SwichyBridge {
  const call = async <T>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  };

  return {
    getBootstrapState: () => call("get_bootstrap_state"),
    updateSettings: (settings) => call("update_settings", { settings }),
    checkEdgeHealth: () => call("check_edge_health"),
    listVoices: () => call("list_voices"),
    setSecretModeSession: () => call("set_secret_mode_session"),
    unlockPasswordVault: (password) => call("unlock_password_vault", { password }),
    saveApiKey: (input) => call("save_api_key", { input }),
    testApiKey: (keyId, khmerCheck) =>
      call("test_api_key", { keyId, khmerCheck }),
    deleteApiKey: (keyId) => call("delete_api_key", { keyId }),
    setDailyLimit: (projectLabel, model, limit) =>
      call("set_daily_limit", { projectLabel, model, limit }),
    setUsedCount: (projectLabel, model, used) =>
      call("set_used_count", { projectLabel, model, used }),
    preflightGeneration: (request) => call("preflight_generation", { request }),
    startGeneration: (request) => call("start_generation", { request }),
    cancelGeneration: (generationId) => call("cancel_generation", { generationId }),
    retryCandidate: (generationId, slot, bypassCache) =>
      call("retry_candidate", { generationId, slot, bypassCache }),
    resumeGeneration: (generationId) => call("resume_generation", { generationId }),
    chooseCandidate: (generationId, slot) =>
      call("choose_candidate", { generationId, slot }),
    listHistory: () => call("list_history"),
    loadGeneration: (generationId) => call("load_generation", { generationId }),
    deleteGeneration: (generationId) => call("delete_generation", { generationId }),
    proposeFilename: (text) => call("propose_filename", { text }),
    exportCandidate: (generationId, slot, format, targetPath, overwrite) =>
      call("export_candidate", { generationId, slot, format, targetPath, overwrite }),
    readAudioBase64: (audioPath) => call("read_audio_base64", { audioPath }),
    revealInFolder: (path) => call("reveal_in_folder", { path }),
    copyDiagnostics: () => call("copy_diagnostics"),
    openSaveDialog: async (defaultName, format) => {
      const { save } = await import("@tauri-apps/plugin-dialog");
      return save({
        defaultPath: `${defaultName}.${format}`,
        filters: [
          {
            name: format.toUpperCase(),
            extensions: [format],
          },
        ],
      });
    },
    openExternalUrl: async (url) => {
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(url);
    },
    onCoreEvent: async (cb) => {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<CoreEvent>("swichy://core-event", (ev) => {
        cb(ev.payload);
      });
      return unlisten;
    },
  };
}

export function createHttpBridge(): SwichyBridge {
  const req = async <T>(
    path: string,
    options?: RequestInit
  ): Promise<T> => {
    const res = await fetch(path, {
      headers: { "Content-Type": "application/json" },
      ...options,
    });
    if (!res.ok) {
      const text = await res.text();
      throw new Error(text || `HTTP ${res.status}`);
    }
    return (await res.json()) as T;
  };

  return {
    getBootstrapState: () => req("/api/bootstrap"),
    updateSettings: (settings) =>
      req("/api/settings", { method: "POST", body: JSON.stringify(settings) }),
    checkEdgeHealth: () => req("/api/edge_health"),
    listVoices: () => req("/api/voices"),
    setSecretModeSession: () =>
      req("/api/secret_mode_session", { method: "POST" }),
    unlockPasswordVault: (password) =>
      req("/api/unlock_vault", {
        method: "POST",
        body: JSON.stringify({ password }),
      }),
    saveApiKey: (input) =>
      req("/api/keys", { method: "POST", body: JSON.stringify(input) }),
    testApiKey: (keyId, khmerCheck) =>
      req("/api/keys/test", {
        method: "POST",
        body: JSON.stringify({ key_id: keyId, khmer_check: khmerCheck }),
      }),
    deleteApiKey: (keyId) =>
      req(`/api/keys/${encodeURIComponent(keyId)}`, { method: "DELETE" }),
    setDailyLimit: (projectLabel, model, limit) =>
      req("/api/quota/limit", {
        method: "POST",
        body: JSON.stringify({ project_label: projectLabel, model, limit }),
      }),
    setUsedCount: (projectLabel, model, used) =>
      req("/api/quota/used", {
        method: "POST",
        body: JSON.stringify({ project_label: projectLabel, model, used }),
      }),
    preflightGeneration: (request) =>
      req("/api/preflight", { method: "POST", body: JSON.stringify(request) }),
    startGeneration: (request) =>
      req("/api/generate", { method: "POST", body: JSON.stringify(request) }),
    cancelGeneration: (generationId) =>
      req("/api/cancel", {
        method: "POST",
        body: JSON.stringify({ generation_id: generationId }),
      }),
    retryCandidate: (generationId, slot, bypassCache) =>
      req("/api/retry", {
        method: "POST",
        body: JSON.stringify({
          generation_id: generationId,
          slot,
          bypass_cache: bypassCache,
        }),
      }),
    resumeGeneration: (generationId) =>
      req("/api/resume", {
        method: "POST",
        body: JSON.stringify({ generation_id: generationId }),
      }),
    chooseCandidate: (generationId, slot) =>
      req("/api/choose", {
        method: "POST",
        body: JSON.stringify({ generation_id: generationId, slot }),
      }),
    listHistory: () => req("/api/history"),
    loadGeneration: (generationId) =>
      req(`/api/generation/${encodeURIComponent(generationId)}`),
    deleteGeneration: (generationId) =>
      req(`/api/generation/${encodeURIComponent(generationId)}`, {
        method: "DELETE",
      }),
    proposeFilename: (text) =>
      req("/api/propose_filename", {
        method: "POST",
        body: JSON.stringify({ text }),
      }),
    exportCandidate: async (generationId, slot, format, targetPath, overwrite) => {
      const out = await req<{ saved_path: string; filename: string }>(
        "/api/export",
        {
          method: "POST",
          body: JSON.stringify({
            generation_id: generationId,
            slot,
            format,
            target_path: targetPath,
            overwrite,
          }),
        }
      );
      const a = document.createElement("a");
      a.href = `/api/download/${encodeURIComponent(out.filename)}`;
      a.download = out.filename;
      document.body.appendChild(a);
      a.click();
      a.remove();
      return out.saved_path;
    },
    readAudioBase64: (audioPath) =>
      req("/api/audio_base64", {
        method: "POST",
        body: JSON.stringify({ audio_path: audioPath }),
      }),
    revealInFolder: async () => {},
    copyDiagnostics: () => req("/api/diagnostics"),
    openSaveDialog: async (defaultName, format) => `${defaultName}.${format}`,
    openExternalUrl: async (url) => {
      window.open(url, "_blank", "noopener,noreferrer");
    },
    onCoreEvent: async (cb) => {
      const es = new EventSource("/api/events");
      es.onmessage = (ev) => {
        try {
          cb(JSON.parse(ev.data) as CoreEvent);
        } catch {
          // ignore malformed keepalive
        }
      };
      return () => es.close();
    },
  };
}

let activeBridge: SwichyBridge | null = null;

export function getBridge(): SwichyBridge {
  if (!activeBridge) {
    activeBridge = isTauri() ? createTauriBridge() : createHttpBridge();
  }
  return activeBridge;
}

export function setBridgeForTests(bridge: SwichyBridge) {
  activeBridge = bridge;
}
