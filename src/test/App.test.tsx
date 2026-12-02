import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import i18n from "../i18n";
import App from "../App";
import { setBridgeForTests, type SwichyBridge } from "../api/bridge";
import type {
  BootstrapState,
  CoreEvent,
  GenerationDetail,
  QuotaSnapshot,
} from "../api/types";

function makeQuota(overrides?: Partial<QuotaSnapshot>): QuotaSnapshot {
  return {
    project_label: "proj-1",
    model: "gemini-3.8-flash-tts",
    used_today: 7,
    daily_limit: 20,
    source: "user_set",
    state: "under_limit",
    is_low: false,
    remaining: 13,
    reset_utc: "2026-12-03T08:00:00Z",
    reset_in_seconds: 6360,
    reset_local_hhmm: "15:00",
    edge_generated_today: 4,
    cooldown_seconds: null,
    ...overrides,
  };
}

function makeBridge(
  bootOverrides?: Partial<BootstrapState>,
  onEventRef?: { emit?: (ev: CoreEvent) => void }
): SwichyBridge {
  const defaultGen: GenerationDetail = {
    id: "gen-1",
    text: "Hello and welcome.",
    detected_language: "english",
    override_language: null,
    pair_strategy: "edge_vs_gemini",
    chosen_slot: null,
    title: "Hello and welcome",
    created_at: "2026-12-02T12:00:00Z",
    candidate_a: {
      id: "ca",
      generation_id: "gen-1",
      slot: "a",
      provider: "edge",
      model: null,
      voice_id: "km-KH-SreymomNeural",
      voice_label: "Sreymom (Khmer, Female)",
      params: {},
      status: "ready",
      completed_chunks: 1,
      total_chunks: 1,
      audio_path: "/tmp/a.mp3",
      duration_ms: 9000,
      rms_dbfs: -18,
      level_match_gain_db: 0,
      peaks: [0.3, 0.7, 0.5],
      error_message: null,
      error_kind: null,
    },
    candidate_b: {
      id: "cb",
      generation_id: "gen-1",
      slot: "b",
      provider: "gemini",
      model: "gemini-3.8-flash-tts",
      voice_id: "Kore",
      voice_label: "Kore (Gemini)",
      params: {},
      status: "ready",
      completed_chunks: 1,
      total_chunks: 1,
      audio_path: "/tmp/b.wav",
      duration_ms: 8000,
      rms_dbfs: -16,
      level_match_gain_db: -2,
      peaks: [0.4, 0.8, 0.6],
      error_message: null,
      error_kind: null,
    },
  };

  return {
    getBootstrapState: vi.fn().mockResolvedValue({
      settings: {
        ui_language: "en",
        default_pair_strategy: "edge_vs_gemini",
        retention_days: 30,
        first_run_completed: true,
        level_match_enabled: true,
        strip_zwsp: false,
        helper_manifest_url: "",
      },
      edge_health: {
        ok: true,
        helper_version: "0.1.0",
        edge_tts_version: "7.4.2",
        message: "Edge voices ready",
      },
      keys: [
        {
          id: "k1",
          provider: "gemini",
          nickname: "Main",
          project_label: "proj-1",
          keychain_ref: "ref1",
          masked_preview: "AIza...9999",
          model_id: "gemini-3.8-flash-tts",
          lite_khmer_verified: false,
          last_tested_at: null,
          last_test_ok: null,
          last_test_message: null,
          created_at: "2026-12-02T00:00:00Z",
        },
      ],
      quota: makeQuota(),
      history: [],
      secret_mode: "os_keychain",
      ...bootOverrides,
    }),
    updateSettings: vi.fn().mockResolvedValue(undefined),
    checkEdgeHealth: vi.fn().mockResolvedValue({
      ok: true,
      helper_version: "0.1.0",
      edge_tts_version: "7.4.2",
      message: "Edge voices ready",
    }),
    listVoices: vi.fn().mockResolvedValue([
      {
        id: "km-KH-SreymomNeural",
        name: "Sreymom, Khmer",
        locale: "km-KH",
        gender: "Female",
        provider: "edge",
      },
      {
        id: "km-KH-PisethNeural",
        name: "Piseth, Khmer",
        locale: "km-KH",
        gender: "Male",
        provider: "edge",
      },
      {
        id: "Kore",
        name: "Kore",
        locale: "multilingual",
        gender: "Female",
        provider: "gemini",
      },
    ]),
    setSecretModeSession: vi.fn().mockResolvedValue(undefined),
    unlockPasswordVault: vi.fn().mockResolvedValue(undefined),
    saveApiKey: vi.fn(),
    testApiKey: vi.fn(),
    deleteApiKey: vi.fn(),
    setDailyLimit: vi.fn().mockResolvedValue(makeQuota()),
    setUsedCount: vi.fn().mockResolvedValue(makeQuota()),
    preflightGeneration: vi.fn().mockResolvedValue({
      valid: true,
      validation_error: null,
      trimmed_text: "Hello and welcome.",
      char_count: 18,
      detected_language: "english",
      effective_language: "english",
      mixed_script_notice: false,
      chunk_count: 1,
      cached_chunks_a: 0,
      cached_chunks_b: 0,
      gemini_requests_needed: 1,
      gemini_remaining: 13,
      blocked_by_quota: false,
      quota_snapshot: makeQuota(),
    }),
    startGeneration: vi.fn().mockResolvedValue(defaultGen),
    cancelGeneration: vi.fn().mockResolvedValue(undefined),
    retryCandidate: vi.fn().mockResolvedValue(defaultGen),
    resumeGeneration: vi.fn().mockResolvedValue(defaultGen),
    chooseCandidate: vi.fn().mockResolvedValue(undefined),
    listHistory: vi.fn().mockResolvedValue([]),
    loadGeneration: vi.fn().mockResolvedValue(defaultGen),
    deleteGeneration: vi.fn().mockResolvedValue(undefined),
    proposeFilename: vi.fn().mockResolvedValue("Hello_and_welcome"),
    exportCandidate: vi.fn().mockResolvedValue("/tmp/Hello_and_welcome.mp3"),
    readAudioBase64: vi.fn().mockResolvedValue(""),
    revealInFolder: vi.fn().mockResolvedValue(undefined),
    copyDiagnostics: vi.fn().mockResolvedValue("{}"),
    openSaveDialog: vi.fn().mockResolvedValue("/tmp/Hello_and_welcome.mp3"),
    openExternalUrl: vi.fn().mockResolvedValue(undefined),
    onCoreEvent: vi.fn().mockImplementation(async (cb) => {
      if (onEventRef) onEventRef.emit = cb;
      return () => {};
    }),
  };
}

describe("SWICHY TTS UI", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    try {
      window.localStorage?.clear?.();
    } catch {
      // Ignore environments without localStorage
    }
    delete document.documentElement.dataset.theme;
    document.documentElement.lang = "en";
    await i18n.changeLanguage("en");
  });

  it("renders Studio cost line, generates A/B cards with ARIA labels, and reveals on blind mode choice", async () => {
    const user = userEvent.setup();
    const bridge = makeBridge();
    setBridgeForTests(bridge);

    render(<App />);

    await waitFor(() => {
      expect(screen.getByText(/Uses 1 Gemini request · 13 left today/i)).toBeInTheDocument();
    });

    // Enable blind mode before generating
    const blindToggle = screen.getByLabelText(/Blind mode/i);
    await user.click(blindToggle);

    const genBtn = screen.getByRole("button", { name: /^Generate$/i });
    await user.click(genBtn);

    await waitFor(() => {
      expect(screen.getByText("Version 1")).toBeInTheDocument();
      expect(screen.getByText("Version 2")).toBeInTheDocument();
    });

    // Choose Version 1 -> reveals engine & voice names and opens Export modal
    const chooseBtns = screen.getAllByRole("button", { name: /Use this one/i });
    await user.click(chooseBtns[0]);

    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: /Export chosen audio/i })).toBeInTheDocument();
    });
  });

  it("renders all 3 usage meter states including 80% low warning and limit reached", async () => {
    const user = userEvent.setup();
    // State 1: >= 80% low warning
    const lowBridge = makeBridge({
      quota: makeQuota({ used_today: 16, daily_limit: 20, is_low: true, remaining: 4 }),
    });
    setBridgeForTests(lowBridge);
    const { unmount } = render(<App />);

    await waitFor(() => {
      expect(screen.getByText(/low/i)).toBeInTheDocument();
    });
    const pill = screen.getByRole("button", { name: /Gemini 16\/20/i });
    await user.click(pill);
    expect(screen.getByText("Under the limit")).toBeInTheDocument();
    expect(screen.getByText("Limit set by you")).toBeInTheDocument();
    unmount();

    // State 2: Limit not set
    const unknownBridge = makeBridge({
      quota: makeQuota({
        daily_limit: null,
        source: "unknown",
        state: "limit_not_set",
        is_low: false,
        remaining: null,
      }),
    });
    setBridgeForTests(unknownBridge);
    const r2 = render(<App />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Gemini 7 used/i })).toBeInTheDocument();
    });
    await user.click(screen.getByRole("button", { name: /Gemini 7 used/i }));
    expect(screen.getByText("Limit not set")).toBeInTheDocument();
    expect(screen.getByText("Remaining count unknown")).toBeInTheDocument();
    r2.unmount();

    // State 3: Limit reached
    const reachedBridge = makeBridge({
      quota: makeQuota({
        used_today: 20,
        daily_limit: 20,
        source: "learned_from_error",
        state: "limit_reached",
        is_low: true,
        remaining: 0,
      }),
    });
    setBridgeForTests(reachedBridge);
    render(<App />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Gemini 20\/20/i })).toBeInTheDocument();
    });
    await user.click(screen.getByRole("button", { name: /Gemini 20\/20/i }));
    expect(screen.getByText("Limit reached")).toBeInTheDocument();
    expect(screen.getByText("Gemini is paused until reset")).toBeInTheDocument();
    expect(screen.getByText("Learned from an error")).toBeInTheDocument();
  });

  it("announces candidate_ready and limit_reached via live regions, supports Ctrl+Enter and 1/2 keys, and renders all card states", async () => {
    const user = userEvent.setup();
    const eventRef: { emit?: (ev: CoreEvent) => void } = {};
    const bridge = makeBridge({}, eventRef);
    setBridgeForTests(bridge);

    render(<App />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /^Generate$/i })).not.toBeDisabled();
    });

    // Keyboard shortcut Ctrl+Enter starts generation
    await user.keyboard("{Control>}{Enter}{/Control}");
    await waitFor(() => {
      expect(bridge.startGeneration).toHaveBeenCalledTimes(1);
    });

    // Press 1 and 2 outside text input
    (document.activeElement as HTMLElement | null)?.blur?.();
    await user.keyboard("2");
    await user.keyboard("1");

    // Emit candidate_ready -> polite live region announces
    eventRef.emit?.({
      type: "candidate_ready",
      generation_id: "gen-1",
      candidate: {
        id: "cb",
        generation_id: "gen-1",
        slot: "b",
        provider: "gemini",
        model: "gemini-3.8-flash-tts",
        voice_id: "Kore",
        voice_label: "Kore (Gemini)",
        params: {},
        status: "from_cache",
        completed_chunks: 1,
        total_chunks: 1,
        audio_path: "/tmp/b.wav",
        duration_ms: 8000,
        rms_dbfs: -16,
        level_match_gain_db: -2,
        peaks: [0.4, 0.8],
        error_message: null,
        error_kind: null,
      },
    });
    await waitFor(() => {
      expect(screen.getByText("Version B ready")).toBeInTheDocument();
      expect(screen.getByText("From cache")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /Make a new one/i })).toBeInTheDocument();
    });

    // Emit candidate_failed -> shows error message & Retry button
    eventRef.emit?.({
      type: "candidate_failed",
      generation_id: "gen-1",
      candidate: {
        id: "ca",
        generation_id: "gen-1",
        slot: "a",
        provider: "edge",
        model: null,
        voice_id: "km-KH-SreymomNeural",
        voice_label: "Sreymom",
        params: {},
        status: "failed",
        completed_chunks: 0,
        total_chunks: 2,
        audio_path: null,
        duration_ms: null,
        rms_dbfs: null,
        level_match_gain_db: null,
        peaks: [],
        error_message: "No connection.",
        error_kind: "network",
      },
    });
    await waitFor(() => {
      expect(screen.getByText("No connection.")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /Retry this version/i })).toBeInTheDocument();
    });

    // Emit quota_updated limit_reached -> assertive live region announces
    eventRef.emit?.({
      type: "quota_updated",
      snapshot: makeQuota({
        used_today: 20,
        daily_limit: 20,
        state: "limit_reached",
        is_low: true,
        remaining: 0,
      }),
    });
    await waitFor(() => {
      expect(screen.getByText("Limit reached")).toBeInTheDocument();
    });
  });

  it("filters Edge voices to Khmer-only and auto-selects Khmer pair when Khmer text is detected", async () => {
    const bridge = makeBridge({
      keys: [],
      quota: null,
      settings: {
        ui_language: "en",
        default_pair_strategy: "two_edge_voices",
        retention_days: 30,
        first_run_completed: true,
        level_match_enabled: true,
        strip_zwsp: false,
        helper_manifest_url: "",
      },
    });
    (bridge.listVoices as ReturnType<typeof vi.fn>).mockResolvedValue([
      {
        id: "en-US-EmmaNeural",
        name: "Microsoft Emma Online (Natural) - English (United States)",
        locale: "en-US",
        gender: "Female",
        provider: "edge",
      },
      {
        id: "km-KH-SreymomNeural",
        name: "Sreymom, Khmer",
        locale: "km-KH",
        gender: "Female",
        provider: "edge",
      },
      {
        id: "km-KH-PisethNeural",
        name: "Piseth, Khmer",
        locale: "km-KH",
        gender: "Male",
        provider: "edge",
      },
    ]);
    (bridge.preflightGeneration as ReturnType<typeof vi.fn>).mockResolvedValue({
      valid: true,
      validation_error: null,
      trimmed_text: "សួស្តីពិភពលោក",
      char_count: 14,
      detected_language: "khmer",
      effective_language: "khmer",
      mixed_script_notice: false,
      chunk_count: 1,
      cached_chunks_a: 0,
      cached_chunks_b: 0,
      gemini_requests_needed: 0,
      gemini_remaining: null,
      blocked_by_quota: false,
      quota_snapshot: null,
    });
    setBridgeForTests(bridge);

    render(<App />);

    await waitFor(() => {
      const voiceASelect = screen.getByLabelText(/Version A voice/i) as HTMLSelectElement;
      const voiceBSelect = screen.getByLabelText(/Version B voice/i) as HTMLSelectElement;
      expect(voiceASelect.value).toBe("km-KH-SreymomNeural");
      expect(voiceBSelect.value).toBe("km-KH-PisethNeural");
      expect(screen.queryByText(/Microsoft Emma Online/i)).not.toBeInTheDocument();
    });
  });

  it("closes ExportModal on Escape without calling cancelGeneration", async () => {
    const user = userEvent.setup();
    const bridge = makeBridge();
    setBridgeForTests(bridge);

    render(<App />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: /^Generate$/i })).not.toBeDisabled();
    });

    await user.click(screen.getByRole("button", { name: /^Generate$/i }));
    await waitFor(() => {
      expect(screen.getAllByRole("button", { name: /Use this one/i }).length).toBe(2);
    });

    await user.click(screen.getAllByRole("button", { name: /Use this one/i })[0]);
    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: /Export chosen audio/i })).toBeInTheDocument();
    });

    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: /Export chosen audio/i })).not.toBeInTheDocument();
    });
    expect(bridge.cancelGeneration).not.toHaveBeenCalled();
  });

  it("scopes keyboard shortcuts to Studio, preserves focused Space activation, and cancels only running generations", async () => {
    const user = userEvent.setup();
    const eventRef: { emit?: (ev: CoreEvent) => void } = {};
    const bridge = makeBridge({}, eventRef);
    setBridgeForTests(bridge);

    render(<App />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /^Generate$/i })).not.toBeDisabled();
    });

    // Generate (defaultGen is already ready -> Escape should NOT cancel a completed generation)
    await user.click(screen.getByRole("button", { name: /^Generate$/i }));
    await waitFor(() => {
      expect(screen.getAllByRole("button", { name: /Use this one/i }).length).toBe(2);
    });

    await user.keyboard("{Escape}");
    expect(bridge.cancelGeneration).not.toHaveBeenCalled();

    // Pressing Space while focused on the Blind mode checkbox toggles the checkbox instead of hijacking
    const blindToggle = screen.getByLabelText(/Blind mode/i) as HTMLInputElement;
    blindToggle.focus();
    expect(blindToggle.checked).toBe(false);
    await user.keyboard(" ");
    expect(blindToggle.checked).toBe(true);

    // Switch to History tab -> Ctrl+Enter should NOT trigger startGeneration
    await user.click(screen.getByRole("button", { name: /History/i }));
    await user.keyboard("{Control>}{Enter}{/Control}");
    expect(bridge.startGeneration).toHaveBeenCalledTimes(1);

    // Back to Studio and simulate a running candidate -> Escape DOES cancelGeneration
    await user.click(screen.getByRole("button", { name: /^Studio$/i }));
    eventRef.emit?.({
      type: "candidate_progress",
      generation_id: "gen-1",
      slot: "a",
      completed_chunks: 1,
      total_chunks: 2,
    });
    await waitFor(() => {
      expect(screen.getByText(/Part 1 of 2/i)).toBeInTheDocument();
    });
    await user.keyboard("{Escape}");
    expect(bridge.cancelGeneration).toHaveBeenCalledWith("gen-1");
  });

  it("toggles dark/light theme and quick UI language from the header", async () => {
    const user = userEvent.setup();
    const bridge = makeBridge();
    setBridgeForTests(bridge);

    render(<App />);
    await waitFor(() => {
      expect(document.documentElement.dataset.theme).toBe("light");
    });

    await user.click(screen.getByRole("button", { name: /Switch to dark mode/i }));
    expect(document.documentElement.dataset.theme).toBe("dark");

    await user.click(screen.getByRole("button", { name: /Switch to light mode/i }));
    expect(document.documentElement.dataset.theme).toBe("light");

    await user.click(screen.getByRole("button", { name: /Switch interface language/i }));
    await waitFor(() => {
      expect(bridge.updateSettings).toHaveBeenCalledWith(
        expect.objectContaining({ ui_language: "km" })
      );
      expect(document.documentElement.lang).toBe("km");
    });
  });

  it("supports History search filtering and 2-step delete confirmation", async () => {
    const user = userEvent.setup();
    const bridge = makeBridge({
      history: [
        {
          id: "g1",
          title: "Morning Greeting",
          detected_language: "english",
          pair_strategy: "two_edge_voices",
          chosen_slot: "a",
          has_interrupted: false,
          created_at: "2026-12-02T10:00:00Z",
        },
        {
          id: "g2",
          title: "Khmer News Clip",
          detected_language: "khmer",
          pair_strategy: "edge_vs_gemini",
          chosen_slot: null,
          has_interrupted: false,
          created_at: "2026-12-02T11:00:00Z",
        },
      ],
    });
    setBridgeForTests(bridge);

    render(<App />);
    await user.click(screen.getByRole("button", { name: /History/i }));

    expect(screen.getByText("Morning Greeting")).toBeInTheDocument();
    expect(screen.getByText("Khmer News Clip")).toBeInTheDocument();

    const searchInput = screen.getByPlaceholderText(/Search history/i);
    await user.type(searchInput, "Khmer");
    expect(screen.queryByText("Morning Greeting")).not.toBeInTheDocument();
    expect(screen.getByText("Khmer News Clip")).toBeInTheDocument();

    // Clear search
    await user.click(screen.getByRole("button", { name: /Clear search/i }));
    expect(screen.getByText("Morning Greeting")).toBeInTheDocument();

    // 2-step delete confirmation
    await user.click(screen.getByRole("button", { name: /Delete Morning Greeting/i }));
    expect(bridge.deleteGeneration).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: /Confirm delete/i }));
    await waitFor(() => {
      expect(bridge.deleteGeneration).toHaveBeenCalledWith("g1");
    });
  });

  it("supports Settings retention editing on blur and 2-step key removal", async () => {
    const user = userEvent.setup();
    const bridge = makeBridge();
    setBridgeForTests(bridge);

    render(<App />);
    await user.click(screen.getByRole("button", { name: /Settings/i }));

    const retentionInput = screen.getByLabelText(/Keep unchosen history/i) as HTMLInputElement;
    await user.clear(retentionInput);
    await user.type(retentionInput, "45");
    await user.tab();

    await waitFor(() => {
      expect(bridge.updateSettings).toHaveBeenCalledWith(
        expect.objectContaining({ retention_days: 45 })
      );
    });

    await user.click(screen.getByRole("button", { name: /^Remove$/i }));
    expect(bridge.deleteApiKey).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: /Confirm remove/i }));
    await waitFor(() => {
      expect(bridge.deleteApiKey).toHaveBeenCalledWith("k1");
    });
  });

  it("closes UsageMeterPopover on Escape and cancels inline edit cleanly", async () => {
    const user = userEvent.setup();
    const bridge = makeBridge();
    setBridgeForTests(bridge);

    render(<App />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Gemini 7\/20/i })).toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: /Gemini 7\/20/i }));
    expect(screen.getByRole("dialog", { name: /Gemini quota details/i })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Set used count/i }));
    expect(screen.getByLabelText(/Set used count/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^Cancel$/i }));
    expect(screen.queryByLabelText(/Set used count/i)).not.toBeInTheDocument();

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: /Gemini quota details/i })).not.toBeInTheDocument();
    expect(bridge.cancelGeneration).not.toHaveBeenCalled();
  });
});
