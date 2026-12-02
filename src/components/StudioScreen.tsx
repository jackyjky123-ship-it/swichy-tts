import React, { useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertCircle,
  AudioLines,
  EyeOff,
  Globe,
  History,
  Info,
  Loader2,
  Moon,
  Settings,
  Sliders,
  Sun,
  X,
} from "lucide-react";
import type {
  ApiKeyRecord,
  CandidateSlot,
  GenerationDetail,
  Language,
  PairStrategy,
  PreflightResult,
  QuotaSnapshot,
  VoiceInfo,
} from "../api/types";
import { UsageMeterPopover } from "./UsageMeterPopover";
import { VersionCard } from "./VersionCard";
import { filterEdgeVoicesForLanguage } from "../utils/voices";
import appLogo from "../assets/logo.png";

const SAMPLE_KHMER = "សួស្តី! នេះគឺជាការសាកល្បងសំឡេងភាសាខ្មែរ។";
const SAMPLE_ENGLISH = "Hello and welcome. This is a short test of both versions.";

interface StudioScreenProps {
  activeTab: "studio" | "history" | "settings";
  onChangeTab: (tab: "studio" | "history" | "settings") => void;
  historyCount: number;
  theme: "light" | "dark";
  onToggleTheme: () => void;
  uiLanguage: string;
  onToggleUiLanguage: () => void;
  text: string;
  onChangeText: (val: string) => void;
  overrideLanguage: Language | null;
  onChangeOverrideLanguage: (lang: Language | null) => void;
  pairStrategy: PairStrategy;
  onChangePairStrategy: (s: PairStrategy) => void;
  voiceA: string;
  onChangeVoiceA: (id: string) => void;
  voiceB: string;
  onChangeVoiceB: (id: string) => void;
  paceB: string;
  onChangePaceB: (p: string) => void;
  styleA: string;
  onChangeStyleA: (s: string) => void;
  styleB: string;
  onChangeStyleB: (s: string) => void;
  voices: VoiceInfo[];
  keys: ApiKeyRecord[];
  quota: QuotaSnapshot | null;
  preflight: PreflightResult | null;
  generation: GenerationDetail | null;
  activeSlot: CandidateSlot;
  playingSlot: CandidateSlot | null;
  progress: number;
  blindMode: boolean;
  onToggleBlindMode: (val: boolean) => void;
  blindFlipped: boolean;
  revealed: boolean;
  levelMatchEnabled: boolean;
  cooldowns: Record<CandidateSlot, number | null>;
  confirmingSpend: boolean;
  startingGeneration: boolean;
  generateError: string | null;
  onDismissGenerateError: () => void;
  onCancelConfirmSpend: () => void;
  onPopoverOpenChange?: (open: boolean) => void;
  onGenerate: () => void;
  onSelectSlot: (slot: CandidateSlot) => void;
  onPlayPause: (slot: CandidateSlot) => void;
  onSeek: (slot: CandidateSlot, frac: number) => void;
  onChoose: (slot: CandidateSlot) => void;
  onOpenExport: (slot: CandidateSlot) => void;
  onCancelGeneration: () => void;
  onRetryCandidate: (slot: CandidateSlot, bypassCache?: boolean) => void;
  onResumeGeneration: () => void;
  onSetDailyLimit: (limit: number) => Promise<void>;
  onSetUsedCount: (used: number) => Promise<void>;
  onOpenAiStudio: () => void;
}

export const StudioScreen: React.FC<StudioScreenProps> = ({
  activeTab,
  onChangeTab,
  historyCount,
  theme,
  onToggleTheme,
  uiLanguage,
  onToggleUiLanguage,
  text,
  onChangeText,
  overrideLanguage,
  onChangeOverrideLanguage,
  pairStrategy,
  onChangePairStrategy,
  voiceA,
  onChangeVoiceA,
  voiceB,
  onChangeVoiceB,
  paceB,
  onChangePaceB,
  styleA,
  onChangeStyleA,
  styleB,
  onChangeStyleB,
  voices,
  keys,
  quota,
  preflight,
  generation,
  activeSlot,
  playingSlot,
  progress,
  blindMode,
  onToggleBlindMode,
  blindFlipped,
  revealed,
  levelMatchEnabled,
  cooldowns,
  confirmingSpend,
  startingGeneration,
  generateError,
  onDismissGenerateError,
  onCancelConfirmSpend,
  onPopoverOpenChange,
  onGenerate,
  onSelectSlot,
  onPlayPause,
  onSeek,
  onChoose,
  onOpenExport,
  onCancelGeneration,
  onRetryCandidate,
  onResumeGeneration,
  onSetDailyLimit,
  onSetUsedCount,
  onOpenAiStudio,
}) => {
  const { t } = useTranslation();

  const effectiveLang = preflight?.effective_language ?? overrideLanguage ?? "english";

  const edgeVoices = useMemo(
    () => filterEdgeVoicesForLanguage(voices, effectiveLang),
    [voices, effectiveLang]
  );
  const geminiVoices = useMemo(
    () => voices.filter((v) => v.provider === "gemini"),
    [voices]
  );

  const hasKey = keys.length > 0;
  const textLangAttr = effectiveLang === "khmer" ? "km" : "en";

  const detectedLabel =
    effectiveLang === "khmer"
      ? t("studio.detectedKhmer")
      : effectiveLang === "mixed"
      ? t("studio.detectedMixed")
      : t("studio.detectedEnglish");

  const isRunning =
    generation !== null &&
    (generation.candidate_a.status === "waiting" ||
      generation.candidate_a.status === "generating" ||
      generation.candidate_b.status === "waiting" ||
      generation.candidate_b.status === "generating");

  const blockedByQuota = preflight?.blocked_by_quota ?? false;
  const geminiCost = preflight?.gemini_requests_needed ?? 0;

  const listA = pairStrategy === "two_gemini" ? geminiVoices : edgeVoices;
  const listB =
    pairStrategy === "edge_vs_gemini" || pairStrategy === "two_gemini"
      ? geminiVoices
      : edgeVoices;

  const displayOrder: CandidateSlot[] =
    blindMode && blindFlipped && !revealed ? ["b", "a"] : ["a", "b"];

  return (
    <>
      <header className="topbar">
        <div className="topbar-left">
          <div className="brand-cluster">
            <span className="brand-mark" aria-hidden="true">
              <img src={appLogo} alt="" className="brand-mark-img" />
            </span>
            <span className="brand">{t("appTitle")}</span>
          </div>

          <nav className="nav-tabs" aria-label="Main navigation">
            <button
              type="button"
              className={`nav-tab${activeTab === "studio" ? " active" : ""}`}
              aria-current={activeTab === "studio" ? "page" : undefined}
              onClick={() => onChangeTab("studio")}
            >
              <Sliders size={15} aria-hidden="true" />
              <span>{t("nav.studio")}</span>
            </button>
            <button
              type="button"
              className={`nav-tab${activeTab === "history" ? " active" : ""}`}
              aria-current={activeTab === "history" ? "page" : undefined}
              onClick={() => onChangeTab("history")}
            >
              <History size={15} aria-hidden="true" />
              <span>{t("nav.history")}</span>
              {historyCount > 0 && (
                <span className="nav-count-badge">{historyCount}</span>
              )}
            </button>
            <button
              type="button"
              className={`nav-tab${activeTab === "settings" ? " active" : ""}`}
              aria-current={activeTab === "settings" ? "page" : undefined}
              onClick={() => onChangeTab("settings")}
            >
              <Settings size={15} aria-hidden="true" />
              <span>{t("nav.settings")}</span>
            </button>
          </nav>
        </div>

        <div className="topbar-right">
          <UsageMeterPopover
            quota={quota}
            hasKey={hasKey}
            onOpenKeySetup={() => onChangeTab("settings")}
            onSetDailyLimit={onSetDailyLimit}
            onSetUsedCount={onSetUsedCount}
            onUseEdgeOnly={() => onChangePairStrategy("two_edge_voices")}
            onOpenAiStudio={onOpenAiStudio}
            onOpenChange={onPopoverOpenChange}
          />

          <button
            type="button"
            className="icon-btn"
            aria-label={t("nav.switchLang")}
            title={t("nav.switchLang")}
            onClick={onToggleUiLanguage}
          >
            <Globe size={15} aria-hidden="true" />
            <span>{uiLanguage === "km" ? "ខ្មែរ" : "EN"}</span>
          </button>

          <button
            type="button"
            className="icon-btn"
            aria-label={
              theme === "dark"
                ? t("nav.switchThemeLight")
                : t("nav.switchThemeDark")
            }
            title={
              theme === "dark"
                ? t("nav.switchThemeLight")
                : t("nav.switchThemeDark")
            }
            onClick={onToggleTheme}
          >
            {theme === "dark" ? (
              <Sun size={16} aria-hidden="true" />
            ) : (
              <Moon size={16} aria-hidden="true" />
            )}
          </button>
        </div>
      </header>

      {activeTab === "studio" && (
        <>
          <div className="composer-card">
            <div className="composer-header">
              <div className="composer-meta-group">
                <span className="chip chip-accent">
                  <Globe size={13} aria-hidden="true" />
                  <select
                    aria-label="Language detection override"
                    className="chip-select"
                    value={overrideLanguage ?? "auto"}
                    onChange={(e) => {
                      const v = e.target.value;
                      onChangeOverrideLanguage(
                        v === "auto" ? null : (v as Language)
                      );
                    }}
                  >
                    <option value="auto">{detectedLabel}</option>
                    <option value="khmer">{t("studio.detectedKhmer")}</option>
                    <option value="english">{t("studio.detectedEnglish")}</option>
                    <option value="mixed">{t("studio.detectedMixed")}</option>
                  </select>
                </span>

                <span className="chip tabular-nums">
                  {t("studio.characters", {
                    count: preflight?.char_count ?? text.trim().length,
                  })}
                </span>

                {preflight && preflight.chunk_count > 1 && (
                  <span className="chip tabular-nums">
                    {t("studio.chunks", { count: preflight.chunk_count })}
                  </span>
                )}
              </div>

              <div className="composer-action-group">
                {text.trim().length === 0 ? (
                  <>
                    <button
                      type="button"
                      className="chip-action-btn khmer-text"
                      lang="km"
                      onClick={() => onChangeText(SAMPLE_KHMER)}
                    >
                      {t("studio.sampleKhmer")}
                    </button>
                    <button
                      type="button"
                      className="chip-action-btn"
                      onClick={() => onChangeText(SAMPLE_ENGLISH)}
                    >
                      {t("studio.sampleEnglish")}
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    className="chip-action-btn"
                    onClick={() => onChangeText("")}
                  >
                    <X size={13} aria-hidden="true" />
                    <span>{t("studio.clearText")}</span>
                  </button>
                )}
              </div>
            </div>

            <textarea
              className="text-input"
              lang={textLangAttr}
              aria-label={t("studio.textInputLabel")}
              placeholder={t("studio.placeholder")}
              value={text}
              onChange={(e) => onChangeText(e.target.value)}
            />
          </div>

          {preflight?.mixed_script_notice && (
            <div className="notice-banner" role="status">
              <span className="banner-text">
                <Info size={16} aria-hidden="true" />
                <span>{t("studio.mixedNotice")}</span>
              </span>
              {hasKey && pairStrategy !== "edge_vs_gemini" && (
                <button
                  type="button"
                  className="link-btn"
                  onClick={() => onChangePairStrategy("edge_vs_gemini")}
                >
                  {t("studio.switchToEdgeVsGemini")}
                </button>
              )}
            </div>
          )}

          <div className="controls-panel">
            <div className="controls-grid">
              <div className="field-group">
                <label className="field-label" htmlFor="compare-strategy">
                  {t("studio.compareLabel")}
                </label>
                <select
                  id="compare-strategy"
                  className="select-input"
                  value={pairStrategy}
                  onChange={(e) =>
                    onChangePairStrategy(e.target.value as PairStrategy)
                  }
                >
                  <option value="edge_vs_gemini" disabled={!hasKey}>
                    {t("studio.strategies.edge_vs_gemini")}
                  </option>
                  <option value="two_edge_voices">
                    {t("studio.strategies.two_edge_voices")}
                  </option>
                  <option value="edge_two_paces">
                    {t("studio.strategies.edge_two_paces")}
                  </option>
                  <option value="two_gemini" disabled={!hasKey}>
                    {t("studio.strategies.two_gemini")}
                  </option>
                </select>
              </div>

              <div className="field-group">
                <label className="field-label" htmlFor="voice-a-select">
                  {pairStrategy === "edge_vs_gemini"
                    ? t("studio.edgeVoiceLabel")
                    : t("studio.voiceALabel")}
                </label>
                <select
                  id="voice-a-select"
                  className="select-input"
                  value={voiceA}
                  onChange={(e) => onChangeVoiceA(e.target.value)}
                >
                  {listA.map((v) => (
                    <option key={v.id} value={v.id}>
                      {v.name}
                    </option>
                  ))}
                </select>
              </div>

              <div className="field-group">
                <label className="field-label" htmlFor="voice-b-select">
                  {pairStrategy === "edge_vs_gemini"
                    ? t("studio.geminiVoiceLabel")
                    : pairStrategy === "edge_two_paces"
                    ? t("studio.paceLabel")
                    : t("studio.voiceBLabel")}
                </label>
                {pairStrategy === "edge_two_paces" ? (
                  <select
                    id="voice-b-select"
                    className="select-input"
                    value={paceB}
                    onChange={(e) => onChangePaceB(e.target.value)}
                  >
                    <option value="-12%">{t("studio.paceSlower")}</option>
                    <option value="+12%">{t("studio.paceFaster")}</option>
                    <option value="+20%">{t("studio.paceFast")}</option>
                  </select>
                ) : (
                  <select
                    id="voice-b-select"
                    className="select-input"
                    value={voiceB}
                    onChange={(e) => onChangeVoiceB(e.target.value)}
                  >
                    {listB.map((v) => (
                      <option key={v.id} value={v.id}>
                        {v.name}
                      </option>
                    ))}
                  </select>
                )}
              </div>

              <button
                type="button"
                className="btn btn-cta"
                disabled={
                  !preflight?.valid ||
                  isRunning ||
                  startingGeneration ||
                  blockedByQuota
                }
                onClick={onGenerate}
              >
                {(isRunning || startingGeneration) && (
                  <Loader2 size={16} className="spin" aria-hidden="true" />
                )}
                <span>
                  {isRunning || startingGeneration
                    ? t("studio.generating")
                    : t("studio.generate")}
                </span>
              </button>
            </div>

            {pairStrategy === "two_gemini" && (
              <div className="style-inputs-grid">
                <div className="field-group">
                  <label className="field-label" htmlFor="style-a">
                    {t("studio.versionALabel")} · {t("studio.styleLabel")}
                  </label>
                  <input
                    id="style-a"
                    className="text-field"
                    placeholder={t("studio.stylePlaceholder")}
                    value={styleA}
                    onChange={(e) => onChangeStyleA(e.target.value)}
                  />
                </div>
                <div className="field-group">
                  <label className="field-label" htmlFor="style-b">
                    {t("studio.versionBLabel")} · {t("studio.styleLabel")}
                  </label>
                  <input
                    id="style-b"
                    className="text-field"
                    placeholder={t("studio.stylePlaceholderB")}
                    value={styleB}
                    onChange={(e) => onChangeStyleB(e.target.value)}
                  />
                </div>
              </div>
            )}
          </div>

          <div className={`cost-line${blockedByQuota ? " blocked" : ""}`}>
            {preflight && !preflight.valid ? (
              <span>{preflight.validation_error}</span>
            ) : blockedByQuota ? (
              <>
                <span>
                  {t("studio.costBlocked", {
                    needed: geminiCost,
                    left: preflight?.gemini_remaining ?? 0,
                  })}
                </span>
                <button
                  type="button"
                  className="link-btn"
                  onClick={() => onChangePairStrategy("two_edge_voices")}
                >
                  {t("studio.useEdgeOnly")}
                </button>
              </>
            ) : geminiCost > 0 ? (
              preflight?.gemini_remaining !== null &&
              preflight?.gemini_remaining !== undefined ? (
                <span>
                  {t("studio.costGemini", {
                    count: geminiCost,
                    left: preflight.gemini_remaining,
                  })}
                </span>
              ) : (
                <span>
                  {t("studio.costGeminiUnknown", { count: geminiCost })}
                </span>
              )
            ) : (
              <span>{t("studio.costFree")}</span>
            )}
          </div>

          {generateError && (
            <div className="error-banner" role="alert">
              <span className="banner-text">
                <AlertCircle size={16} aria-hidden="true" />
                <span>{generateError}</span>
              </span>
              <button
                type="button"
                className="btn btn-sm"
                aria-label={t("studio.cancel")}
                onClick={onDismissGenerateError}
              >
                <X size={14} aria-hidden="true" />
              </button>
            </div>
          )}

          {confirmingSpend && (
            <div className="notice-banner" role="alert">
              <span className="banner-text">
                <Info size={16} aria-hidden="true" />
                <span>
                  {t("studio.confirmGeminiSpend", { count: geminiCost })}
                </span>
              </span>
              <div className="banner-actions">
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={onCancelConfirmSpend}
                >
                  {t("studio.cancel")}
                </button>
                <button
                  type="button"
                  className="btn btn-sm btn-solid-primary"
                  onClick={onGenerate}
                >
                  {t("studio.generate")}
                </button>
              </div>
            </div>
          )}

          {generation ? (
            <div className="cards-grid">
              {displayOrder.map((slot, idx) => {
                const cand =
                  slot === "a"
                    ? generation.candidate_a
                    : generation.candidate_b;
                const displayBadge =
                  blindMode && !revealed
                    ? String(idx + 1)
                    : slot.toUpperCase();
                return (
                  <VersionCard
                    key={cand.id}
                    candidate={cand}
                    displayBadge={displayBadge}
                    blindModeActive={blindMode}
                    revealed={revealed}
                    isActive={activeSlot === slot}
                    isPlaying={playingSlot === slot}
                    isChosen={generation.chosen_slot === slot}
                    levelMatchEnabled={levelMatchEnabled}
                    progress={progress}
                    cooldownSeconds={cooldowns[slot]}
                    onSelectCard={() => onSelectSlot(slot)}
                    onPlayPause={() => onPlayPause(slot)}
                    onSeek={(frac) => onSeek(slot, frac)}
                    onChoose={() => onChoose(slot)}
                    onOpenExport={() => onOpenExport(slot)}
                    onCancel={onCancelGeneration}
                    onRetry={() => onRetryCandidate(slot, false)}
                    onRemake={() => onRetryCandidate(slot, true)}
                    onResume={onResumeGeneration}
                  />
                );
              })}
            </div>
          ) : (
            <div className="empty-compare-box">
              <div className="empty-compare-icon" aria-hidden="true">
                <AudioLines size={22} />
              </div>
              <h2 className="empty-compare-title">{t("studio.emptyTitle")}</h2>
              <p className="empty-compare-subtitle">
                {t("studio.emptySubtitle")}
              </p>
            </div>
          )}

          <footer className="studio-footer">
            <label className="toggle-label">
              <input
                type="checkbox"
                className="toggle-checkbox"
                checked={blindMode}
                onChange={(e) => onToggleBlindMode(e.target.checked)}
              />
              <span>{t("studio.blindMode")}</span>
              {blindMode && !revealed && (
                <span className="chip chip-accent">
                  <EyeOff size={13} aria-hidden="true" />
                  <span>{t("studio.blindActiveHint")}</span>
                </span>
              )}
            </label>

            <div className="hint-cluster">
              <span className="hint-text">{t("studio.switchHint")}</span>
              <span className="kbd-chip">{t("studio.shortcutsLabel")}</span>
            </div>
          </footer>
        </>
      )}
    </>
  );
};
