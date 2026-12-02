import React, { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  ApiKeyRecord,
  AppSettings,
  CandidateSlot,
  GenerationDetail,
  GenerationSummary,
  HealthStatus,
  Language,
  PairStrategy,
  PreflightResult,
  QuotaSnapshot,
  VersionSpec,
  VoiceInfo,
} from "./api/types";
import { getBridge } from "./api/bridge";
import { CompareAudioEngine } from "./audio/CompareAudioEngine";
import { StudioScreen } from "./components/StudioScreen";
import { HistoryView } from "./components/HistoryView";
import { SettingsView } from "./components/SettingsView";
import { ExportModal } from "./components/ExportModal";
import { FirstRunModal } from "./components/FirstRunModal";
import { LiveRegion } from "./components/LiveRegion";
import { filterEdgeVoicesForLanguage } from "./utils/voices";

const DEFAULT_SAMPLE_TEXT = "Hello and welcome. This is a short test of both versions.";
const THEME_STORAGE_KEY = "swichy-theme";

function readInitialTheme(): "light" | "dark" {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "dark" || saved === "light") return saved;
  } catch {
    // Ignore restricted storage environments
  }
  return "light";
}

function isCandidateReady(status: string): boolean {
  return status === "ready" || status === "from_cache";
}

function isCandidateRunning(status: string): boolean {
  return status === "waiting" || status === "generating";
}

export const App: React.FC = () => {
  const { i18n, t } = useTranslation();
  const bridge = getBridge();

  const [theme, setTheme] = useState<"light" | "dark">(readInitialTheme);
  const [activeTab, setActiveTab] = useState<"studio" | "history" | "settings">("studio");
  const [settings, setSettings] = useState<AppSettings>({
    ui_language: "en",
    default_pair_strategy: "two_edge_voices",
    retention_days: 30,
    first_run_completed: true,
    level_match_enabled: true,
    strip_zwsp: false,
    helper_manifest_url: "",
  });
  const [edgeHealth, setEdgeHealth] = useState<HealthStatus>({
    ok: true,
    helper_version: null,
    edge_tts_version: null,
    message: "Checking...",
  });
  const [voices, setVoices] = useState<VoiceInfo[]>([]);
  const [keys, setKeys] = useState<ApiKeyRecord[]>([]);
  const [quota, setQuota] = useState<QuotaSnapshot | null>(null);
  const [history, setHistory] = useState<GenerationSummary[]>([]);
  const [showFirstRun, setShowFirstRun] = useState(false);

  const [text, setText] = useState(DEFAULT_SAMPLE_TEXT);
  const [overrideLanguage, setOverrideLanguage] = useState<Language | null>(null);
  const [pairStrategy, setPairStrategy] = useState<PairStrategy>("two_edge_voices");
  const [voiceA, setVoiceA] = useState("km-KH-SreymomNeural");
  const [voiceB, setVoiceB] = useState("km-KH-PisethNeural");
  const [paceB, setPaceB] = useState("+12%");
  const [styleA, setStyleA] = useState("");
  const [styleB, setStyleB] = useState("");
  const [preflight, setPreflight] = useState<PreflightResult | null>(null);
  const [confirmingSpend, setConfirmingSpend] = useState(false);
  const [startingGeneration, setStartingGeneration] = useState(false);
  const [generateError, setGenerateError] = useState<string | null>(null);
  const [popoverOpen, setPopoverOpen] = useState(false);

  const [generation, setGeneration] = useState<GenerationDetail | null>(null);
  const [activeSlot, setActiveSlot] = useState<CandidateSlot>("a");
  const [playingSlot, setPlayingSlot] = useState<CandidateSlot | null>(null);
  const [progress, setProgress] = useState(0);
  const [blindMode, setBlindMode] = useState(false);
  const [blindFlipped, setBlindFlipped] = useState(false);
  const [revealed, setRevealed] = useState(false);
  const [cooldowns, setCooldowns] = useState<Record<CandidateSlot, number | null>>({
    a: null,
    b: null,
  });
  const [exportSlot, setExportSlot] = useState<CandidateSlot | null>(null);

  const [politeMsg, setPoliteMsg] = useState("");
  const [assertiveMsg, setAssertiveMsg] = useState("");

  const audioRef = useRef<CompareAudioEngine | null>(null);
  if (!audioRef.current) {
    audioRef.current = new CompareAudioEngine((slot, prog, playing) => {
      setActiveSlot(slot);
      setProgress(prog);
      setPlayingSlot(playing ? slot : null);
    });
  }

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // Ignore restricted storage environments
    }
  }, [theme]);

  const refreshBootstrap = useCallback(async () => {
    try {
      const boot = await bridge.getBootstrapState();
      setSettings(boot.settings);
      setEdgeHealth(boot.edge_health);
      setKeys(boot.keys);
      setQuota(boot.quota);
      setHistory(boot.history);
      setShowFirstRun(!boot.settings.first_run_completed);
      void i18n.changeLanguage(boot.settings.ui_language);
      document.documentElement.lang = boot.settings.ui_language;
      if (boot.keys.length > 0 && boot.settings.default_pair_strategy === "two_edge_voices") {
        setPairStrategy("edge_vs_gemini");
      } else {
        setPairStrategy(boot.settings.default_pair_strategy);
      }
      const vList = await bridge.listVoices();
      setVoices(vList);
    } catch {
      // Allow browser/test harness initialization without crashing
    }
  }, [bridge, i18n]);

  useEffect(() => {
    void refreshBootstrap();
  }, [refreshBootstrap]);

  useEffect(() => {
    audioRef.current?.setLevelMatchEnabled(settings.level_match_enabled);
  }, [settings.level_match_enabled]);

  const effectiveLang: Language =
    preflight?.effective_language ?? overrideLanguage ?? "english";

  // Adjust default voice selections when strategy or effective language changes
  useEffect(() => {
    const edgeV = filterEdgeVoicesForLanguage(voices, effectiveLang);
    const gemV = voices.filter((v) => v.provider === "gemini");
    if (pairStrategy === "edge_vs_gemini") {
      if (edgeV.length && !edgeV.some((v) => v.id === voiceA)) {
        setVoiceA(edgeV[0].id);
      }
      if (gemV.length && !gemV.some((v) => v.id === voiceB)) {
        setVoiceB(gemV[0].id);
      }
    } else if (pairStrategy === "two_gemini") {
      if (gemV.length && !gemV.some((v) => v.id === voiceA)) {
        setVoiceA(gemV[0].id);
      }
      if (gemV.length > 1 && !gemV.some((v) => v.id === voiceB)) {
        setVoiceB(gemV[1].id);
      }
    } else {
      let nextA = voiceA;
      if (edgeV.length && !edgeV.some((v) => v.id === voiceA)) {
        nextA = edgeV[0].id;
        setVoiceA(nextA);
      }
      if (
        edgeV.length > 1 &&
        (!edgeV.some((v) => v.id === voiceB) ||
          (pairStrategy === "two_edge_voices" && voiceB === nextA))
      ) {
        const distinct = edgeV.find((v) => v.id !== nextA) ?? edgeV[1];
        setVoiceB(distinct.id);
      } else if (edgeV.length === 1 && voiceB !== edgeV[0].id) {
        setVoiceB(edgeV[0].id);
      }
    }
  }, [pairStrategy, voices, effectiveLang, voiceA, voiceB]);

  const buildRequest = useCallback(() => {
    const findLabel = (id: string) =>
      voices.find((v) => v.id === id)?.name ?? id;

    let versionA: VersionSpec;
    let versionB: VersionSpec;

    if (pairStrategy === "edge_vs_gemini") {
      versionA = {
        provider: "edge",
        voice_id: voiceA,
        voice_label: findLabel(voiceA),
        params: {},
      };
      versionB = {
        provider: "gemini",
        model: keys[0]?.model_id,
        voice_id: voiceB,
        voice_label: findLabel(voiceB),
        params: {},
      };
    } else if (pairStrategy === "edge_two_paces") {
      versionA = {
        provider: "edge",
        voice_id: voiceA,
        voice_label: findLabel(voiceA),
        params: { rate: "+0%" },
      };
      versionB = {
        provider: "edge",
        voice_id: voiceA,
        voice_label: `${findLabel(voiceA)} (${paceB})`,
        params: { rate: paceB },
      };
    } else if (pairStrategy === "two_gemini") {
      versionA = {
        provider: "gemini",
        model: keys[0]?.model_id,
        voice_id: voiceA,
        voice_label: findLabel(voiceA),
        params: { style: styleA || undefined },
      };
      versionB = {
        provider: "gemini",
        model: keys[0]?.model_id,
        voice_id: voiceB,
        voice_label: findLabel(voiceB),
        params: { style: styleB || undefined },
      };
    } else {
      versionA = {
        provider: "edge",
        voice_id: voiceA,
        voice_label: findLabel(voiceA),
        params: {},
      };
      versionB = {
        provider: "edge",
        voice_id: voiceB,
        voice_label: findLabel(voiceB),
        params: {},
      };
    }

    return {
      text,
      override_language: overrideLanguage,
      pair_strategy: pairStrategy,
      version_a: versionA,
      version_b: versionB,
      api_key_id: keys[0]?.id ?? null,
    };
  }, [text, overrideLanguage, pairStrategy, voiceA, voiceB, paceB, styleA, styleB, voices, keys]);

  const prevTextRef = useRef(text);
  useEffect(() => {
    let cancelled = false;
    const isTextEdit = prevTextRef.current !== text;
    prevTextRef.current = text;
    const req = buildRequest();

    const runPreflight = () => {
      void bridge
        .preflightGeneration(req)
        .then((res) => {
          if (!cancelled) {
            setPreflight(res);
            setConfirmingSpend(false);
          }
        })
        .catch(() => {});
    };

    if (!isTextEdit) {
      runPreflight();
      return () => {
        cancelled = true;
      };
    }

    const timer = window.setTimeout(runPreflight, 120);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [buildRequest, bridge, text]);

  const loadCandidateAudio = useCallback(
    async (slot: CandidateSlot, audioPath: string | null, gainDb: number | null) => {
      if (!audioPath) return;
      try {
        const b64 = await bridge.readAudioBase64(audioPath);
        await audioRef.current?.loadBase64(slot, b64, gainDb ?? 0);
      } catch {
        // Ignore audio decode errors in test environments without WebAudio
      }
    },
    [bridge]
  );

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void bridge
      .onCoreEvent((ev) => {
        if (ev.type === "candidate_progress") {
          setGeneration((prev) => {
            if (!prev || prev.id !== ev.generation_id) return prev;
            const key = ev.slot === "a" ? "candidate_a" : "candidate_b";
            return {
              ...prev,
              [key]: {
                ...prev[key],
                status: "generating",
                completed_chunks: ev.completed_chunks,
                total_chunks: ev.total_chunks,
              },
            };
          });
        } else if (ev.type === "candidate_ready") {
          setCooldowns((c) => ({ ...c, [ev.candidate.slot]: null }));
          setGeneration((prev) => {
            if (!prev || prev.id !== ev.generation_id) return prev;
            const key = ev.candidate.slot === "a" ? "candidate_a" : "candidate_b";
            return { ...prev, [key]: ev.candidate };
          });
          setPoliteMsg(`Version ${ev.candidate.slot.toUpperCase()} ready`);
          void loadCandidateAudio(
            ev.candidate.slot,
            ev.candidate.audio_path,
            ev.candidate.level_match_gain_db
          );
        } else if (ev.type === "candidate_failed") {
          setGeneration((prev) => {
            if (!prev || prev.id !== ev.generation_id) return prev;
            const key = ev.candidate.slot === "a" ? "candidate_a" : "candidate_b";
            return { ...prev, [key]: ev.candidate };
          });
          setAssertiveMsg(
            `Version ${ev.candidate.slot.toUpperCase()} failed: ${ev.candidate.error_message ?? ""}`
          );
        } else if (ev.type === "quota_updated") {
          setQuota(ev.snapshot);
          if (ev.snapshot.state === "limit_reached") {
            setAssertiveMsg(t("meter.limitReached"));
          }
        } else if (ev.type === "cooldown_tick") {
          setCooldowns((c) => ({ ...c, [ev.slot]: ev.seconds_remaining }));
        }
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      unlisten?.();
    };
  }, [bridge, loadCandidateAudio, t]);

  const isGenerationRunning =
    generation !== null &&
    (isCandidateRunning(generation.candidate_a.status) ||
      isCandidateRunning(generation.candidate_b.status));

  const handleGenerate = useCallback(async () => {
    if (
      !preflight?.valid ||
      preflight.blocked_by_quota ||
      startingGeneration ||
      isGenerationRunning
    ) {
      return;
    }
    if (preflight.gemini_requests_needed > 1 && !confirmingSpend) {
      setConfirmingSpend(true);
      return;
    }

    setConfirmingSpend(false);
    setGenerateError(null);
    setStartingGeneration(true);

    try {
      audioRef.current?.clear();
      setRevealed(false);
      setBlindFlipped(Math.random() < 0.5);
      setActiveSlot("a");
      setProgress(0);
      setPlayingSlot(null);
      setCooldowns({ a: null, b: null });

      const detail = await bridge.startGeneration(buildRequest());
      setGeneration(detail);
      const hist = await bridge.listHistory();
      setHistory(hist);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setGenerateError(t("studio.startError", { message }));
    } finally {
      setStartingGeneration(false);
    }
  }, [
    preflight,
    startingGeneration,
    isGenerationRunning,
    confirmingSpend,
    bridge,
    buildRequest,
    t,
  ]);

  const handleChoose = useCallback(
    async (slot: CandidateSlot) => {
      if (!generation) return;
      await bridge.chooseCandidate(generation.id, slot);
      setRevealed(true);
      setGeneration({ ...generation, chosen_slot: slot });
      setExportSlot(slot);
    },
    [generation, bridge]
  );

  // Global keyboard shortcuts: Ctrl/Cmd+Enter, Space, 1/2, Ctrl/Cmd+S, Esc
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const modalOpen = showFirstRun || exportSlot !== null;
      if (modalOpen || activeTab !== "studio") return;

      const target = e.target as HTMLElement | null;
      const tagName = target?.tagName;
      const isTextControl =
        tagName === "TEXTAREA" ||
        tagName === "INPUT" ||
        tagName === "SELECT" ||
        target?.isContentEditable === true;
      const isInteractiveControl =
        isTextControl ||
        tagName === "BUTTON" ||
        tagName === "A" ||
        target?.getAttribute("role") === "button" ||
        target?.getAttribute("role") === "slider";

      if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
        e.preventDefault();
        void handleGenerate();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        if (generation) {
          const preferred = generation.chosen_slot ?? activeSlot;
          const preferredCand =
            preferred === "a" ? generation.candidate_a : generation.candidate_b;
          const fallbackSlot: CandidateSlot = preferred === "a" ? "b" : "a";
          const fallbackCand =
            fallbackSlot === "a" ? generation.candidate_a : generation.candidate_b;

          if (isCandidateReady(preferredCand.status)) {
            e.preventDefault();
            setExportSlot(preferred);
          } else if (isCandidateReady(fallbackCand.status)) {
            e.preventDefault();
            setExportSlot(fallbackSlot);
          }
        }
        return;
      }

      if (e.key === "Escape") {
        if (!e.defaultPrevented && !popoverOpen && generation && isGenerationRunning) {
          void bridge.cancelGeneration(generation.id);
        }
        return;
      }

      if (e.key === " ") {
        if (isInteractiveControl) return;
        e.preventDefault();
        audioRef.current?.togglePlayPause(activeSlot);
      } else if (e.key === "1") {
        if (isTextControl) return;
        e.preventDefault();
        const slot = blindMode && blindFlipped && !revealed ? "b" : "a";
        audioRef.current?.switchSlot(slot);
      } else if (e.key === "2") {
        if (isTextControl) return;
        e.preventDefault();
        const slot = blindMode && blindFlipped && !revealed ? "a" : "b";
        audioRef.current?.switchSlot(slot);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    showFirstRun,
    exportSlot,
    activeTab,
    popoverOpen,
    handleGenerate,
    generation,
    isGenerationRunning,
    activeSlot,
    blindMode,
    blindFlipped,
    revealed,
    bridge,
  ]);

  const handleUpdateSettings = async (next: AppSettings) => {
    setSettings(next);
    await bridge.updateSettings(next);
    if (next.ui_language !== i18n.language) {
      await i18n.changeLanguage(next.ui_language);
      document.documentElement.lang = next.ui_language;
    }
  };

  const resetForLoadedGeneration = useCallback((detail: GenerationDetail) => {
    audioRef.current?.clear();
    setProgress(0);
    setPlayingSlot(null);
    setCooldowns({ a: null, b: null });
    setConfirmingSpend(false);
    setGenerateError(null);
    setRevealed(detail.chosen_slot !== null);
    setActiveSlot(detail.chosen_slot ?? "a");
    setGeneration(detail);
    setText(detail.text);
    setActiveTab("studio");
  }, []);

  return (
    <main className="app-shell">
      <div className="studio-frame">
        <LiveRegion politeMessage={politeMsg} assertiveMessage={assertiveMsg} />

        <StudioScreen
          activeTab={activeTab}
          onChangeTab={setActiveTab}
          historyCount={history.length}
          theme={theme}
          onToggleTheme={() => setTheme((prev) => (prev === "light" ? "dark" : "light"))}
          uiLanguage={settings.ui_language}
          onToggleUiLanguage={() =>
            void handleUpdateSettings({
              ...settings,
              ui_language: settings.ui_language === "en" ? "km" : "en",
            })
          }
          text={text}
          onChangeText={setText}
          overrideLanguage={overrideLanguage}
          onChangeOverrideLanguage={setOverrideLanguage}
          pairStrategy={pairStrategy}
          onChangePairStrategy={setPairStrategy}
          voiceA={voiceA}
          onChangeVoiceA={setVoiceA}
          voiceB={voiceB}
          onChangeVoiceB={setVoiceB}
          paceB={paceB}
          onChangePaceB={setPaceB}
          styleA={styleA}
          onChangeStyleA={setStyleA}
          styleB={styleB}
          onChangeStyleB={setStyleB}
          voices={voices}
          keys={keys}
          quota={quota}
          preflight={preflight}
          generation={generation}
          activeSlot={activeSlot}
          playingSlot={playingSlot}
          progress={progress}
          blindMode={blindMode}
          onToggleBlindMode={setBlindMode}
          blindFlipped={blindFlipped}
          revealed={revealed}
          levelMatchEnabled={settings.level_match_enabled}
          cooldowns={cooldowns}
          confirmingSpend={confirmingSpend}
          startingGeneration={startingGeneration}
          generateError={generateError}
          onDismissGenerateError={() => setGenerateError(null)}
          onCancelConfirmSpend={() => setConfirmingSpend(false)}
          onPopoverOpenChange={setPopoverOpen}
          onGenerate={() => void handleGenerate()}
          onSelectSlot={(s) => audioRef.current?.switchSlot(s)}
          onPlayPause={(s) => audioRef.current?.togglePlayPause(s)}
          onSeek={(s, f) => audioRef.current?.seekRelative(s, f)}
          onChoose={(s) => void handleChoose(s)}
          onOpenExport={(s) => setExportSlot(s)}
          onCancelGeneration={() => {
            if (generation) void bridge.cancelGeneration(generation.id);
          }}
          onRetryCandidate={(s, bypass) => {
            if (generation) {
              void bridge.retryCandidate(generation.id, s, bypass).then(setGeneration);
            }
          }}
          onResumeGeneration={() => {
            if (generation) {
              void bridge.resumeGeneration(generation.id).then(setGeneration);
            }
          }}
          onSetDailyLimit={async (lim) => {
            if (!keys[0]) return;
            const snap = await bridge.setDailyLimit(keys[0].project_label, keys[0].model_id, lim);
            setQuota(snap);
          }}
          onSetUsedCount={async (used) => {
            if (!keys[0]) return;
            const snap = await bridge.setUsedCount(keys[0].project_label, keys[0].model_id, used);
            setQuota(snap);
          }}
          onOpenAiStudio={() =>
            void bridge.openExternalUrl("https://aistudio.google.com/rate-limit")
          }
        />

        {activeTab === "history" && (
          <HistoryView
            items={history}
            onGoToStudio={() => setActiveTab("studio")}
            onOpenGeneration={async (id) => {
              const detail = await bridge.loadGeneration(id);
              if (detail) {
                resetForLoadedGeneration(detail);
                void loadCandidateAudio(
                  "a",
                  detail.candidate_a.audio_path,
                  detail.candidate_a.level_match_gain_db
                );
                void loadCandidateAudio(
                  "b",
                  detail.candidate_b.audio_path,
                  detail.candidate_b.level_match_gain_db
                );
              }
            }}
            onResumeGeneration={async (id) => {
              const detail = await bridge.resumeGeneration(id);
              resetForLoadedGeneration(detail);
              void loadCandidateAudio(
                "a",
                detail.candidate_a.audio_path,
                detail.candidate_a.level_match_gain_db
              );
              void loadCandidateAudio(
                "b",
                detail.candidate_b.audio_path,
                detail.candidate_b.level_match_gain_db
              );
            }}
            onDeleteGeneration={async (id) => {
              await bridge.deleteGeneration(id);
              setHistory(await bridge.listHistory());
            }}
          />
        )}

        {activeTab === "settings" && (
          <SettingsView
            settings={settings}
            edgeHealth={edgeHealth}
            keys={keys}
            onUpdateSettings={handleUpdateSettings}
            onRecheckEdge={async () => setEdgeHealth(await bridge.checkEdgeHealth())}
            onCopyDiagnostics={() => bridge.copyDiagnostics()}
            onOpenExternalUrl={(url) => void bridge.openExternalUrl(url)}
            onSaveKey={async (input) => {
              const res = await bridge.saveApiKey(input);
              if (!res.keychain_unavailable) {
                await refreshBootstrap();
              }
              return {
                keychainUnavailable: res.keychain_unavailable,
                message: res.message,
              };
            }}
            onSetSessionOnly={() => bridge.setSecretModeSession()}
            onUnlockVault={(pw) => bridge.unlockPasswordVault(pw)}
            onTestKey={async (id, khmer) => {
              await bridge.testApiKey(id, khmer);
              await refreshBootstrap();
            }}
            onDeleteKey={async (id) => {
              await bridge.deleteApiKey(id);
              await refreshBootstrap();
            }}
          />
        )}
      </div>

      {showFirstRun && (
        <FirstRunModal
          uiLanguage={settings.ui_language}
          edgeHealth={edgeHealth}
          onChangeLanguage={(lang) =>
            void handleUpdateSettings({ ...settings, ui_language: lang })
          }
          onSaveKey={async (input) => {
            const res = await bridge.saveApiKey(input);
            await refreshBootstrap();
            return {
              keychainUnavailable: res.keychain_unavailable,
              message: res.message,
            };
          }}
          onComplete={() => {
            setShowFirstRun(false);
            void handleUpdateSettings({ ...settings, first_run_completed: true });
          }}
        />
      )}

      {exportSlot && generation && (
        <ExportModal
          generationId={generation.id}
          slot={exportSlot}
          sourceText={generation.text}
          onClose={() => setExportSlot(null)}
        />
      )}
    </main>
  );
};

export default App;
