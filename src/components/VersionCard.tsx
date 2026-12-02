import React from "react";
import { useTranslation } from "react-i18next";
import {
  AlertCircle,
  Check,
  Download,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
} from "lucide-react";
import type { CandidateView } from "../api/types";
import { WaveformBar } from "./WaveformBar";

interface VersionCardProps {
  candidate: CandidateView;
  displayBadge: string;
  blindModeActive: boolean;
  revealed: boolean;
  isActive: boolean;
  isPlaying: boolean;
  isChosen: boolean;
  levelMatchEnabled: boolean;
  progress: number;
  cooldownSeconds?: number | null;
  onSelectCard: () => void;
  onPlayPause: () => void;
  onSeek: (fraction: number) => void;
  onChoose: () => void;
  onOpenExport: () => void;
  onCancel: () => void;
  onRetry: () => void;
  onRemake: () => void;
  onResume: () => void;
}

function formatDuration(ms: number | null): string {
  if (ms === null || ms < 0) return "--:--";
  const totalSec = Math.round(ms / 1000);
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

export const VersionCard: React.FC<VersionCardProps> = ({
  candidate,
  displayBadge,
  blindModeActive,
  revealed,
  isActive,
  isPlaying,
  isChosen,
  levelMatchEnabled,
  progress,
  cooldownSeconds,
  onSelectCard,
  onPlayPause,
  onSeek,
  onChoose,
  onOpenExport,
  onCancel,
  onRetry,
  onRemake,
  onResume,
}) => {
  const { t } = useTranslation();

  const hideNames = blindModeActive && !revealed;
  const providerName = candidate.provider === "edge" ? "Edge" : "Gemini";
  const shortVoice = candidate.voice_label.split(" ")[0] || candidate.voice_id;
  const titleText = hideNames
    ? `Version ${displayBadge}`
    : `${providerName} · ${shortVoice}`;

  const playAriaLabel = isPlaying
    ? `Pause version ${displayBadge}, ${hideNames ? "hidden" : `${providerName}, ${shortVoice}`}`
    : `Play version ${displayBadge}, ${hideNames ? "hidden" : `${providerName}, ${shortVoice}`}`;

  const isReady =
    candidate.status === "ready" || candidate.status === "from_cache";

  const durationText =
    isReady && isActive && progress > 0 && candidate.duration_ms !== null
      ? `${formatDuration(Math.round(candidate.duration_ms * progress))} / ${formatDuration(candidate.duration_ms)}`
      : formatDuration(candidate.duration_ms);

  return (
    <section
      className={`version-card${isReady ? " selectable" : ""}${isActive ? " active" : ""}${isChosen ? " chosen" : ""}`}
      aria-label={`Version ${displayBadge}`}
      onClick={() => {
        if (isReady) onSelectCard();
      }}
    >
      <div className="version-card-header">
        <div className="version-title-row">
          <span className="slot-badge">{displayBadge}</span>
          <span>{titleText}</span>
          {isActive && isReady && (
            <span className="chip chip-accent">{t("studio.activeBadge")}</span>
          )}
          {candidate.status === "from_cache" && (
            <span className="chip">{t("studio.fromCache")}</span>
          )}
        </div>
        <span className="duration-label">{durationText}</span>
      </div>

      {candidate.status === "waiting" && (
        <div className="card-status-body">
          <p className="card-status-text">{t("studio.waiting")}</p>
          <div>
            <button
              type="button"
              className="btn btn-sm"
              onClick={(e) => {
                e.stopPropagation();
                onCancel();
              }}
            >
              {t("studio.cancel")}
            </button>
          </div>
        </div>
      )}

      {candidate.status === "generating" && (
        <div className="card-status-body">
          <div>
            <p className="card-status-text tabular-nums">
              {cooldownSeconds && cooldownSeconds > 0
                ? t("studio.rateLimitWait", { seconds: cooldownSeconds })
                : t("studio.partProgress", {
                    done: candidate.completed_chunks,
                    total: Math.max(1, candidate.total_chunks),
                  })}
            </p>
            <div className="meter-bar-track">
              <div
                className="meter-bar-fill"
                style={{
                  width: `${Math.round(
                    (candidate.completed_chunks /
                      Math.max(1, candidate.total_chunks)) *
                      100
                  )}%`,
                }}
              />
            </div>
          </div>
          <div>
            <button
              type="button"
              className="btn btn-sm"
              onClick={(e) => {
                e.stopPropagation();
                onCancel();
              }}
            >
              {t("studio.cancel")}
            </button>
          </div>
        </div>
      )}

      {candidate.status === "failed" && (
        <div className="card-status-body">
          <p className="card-error-text" role="alert">
            <AlertCircle
              size={16}
              className="status-icon-danger"
              aria-hidden="true"
            />
            <span>
              {candidate.error_message || t("studio.generationFailed")}
            </span>
          </p>
          <div>
            <button
              type="button"
              className="btn btn-sm"
              onClick={(e) => {
                e.stopPropagation();
                onRetry();
              }}
            >
              <RefreshCw size={15} aria-hidden="true" />
              <span>{t("studio.retryVersion")}</span>
            </button>
          </div>
        </div>
      )}

      {candidate.status === "interrupted" && (
        <div className="card-status-body">
          <p className="card-status-text">{t("studio.interrupted")}</p>
          <div>
            <button
              type="button"
              className="btn btn-sm btn-primary"
              onClick={(e) => {
                e.stopPropagation();
                onResume();
              }}
            >
              <RotateCcw size={15} aria-hidden="true" />
              <span>{t("studio.resume")}</span>
            </button>
          </div>
        </div>
      )}

      {candidate.status === "cancelled" && (
        <div className="card-status-body">
          <p className="card-status-text">{t("studio.cancelled")}</p>
          <div>
            <button
              type="button"
              className="btn btn-sm"
              onClick={(e) => {
                e.stopPropagation();
                onRetry();
              }}
            >
              <RefreshCw size={15} aria-hidden="true" />
              <span>{t("studio.retryVersion")}</span>
            </button>
          </div>
        </div>
      )}

      {isReady && (
        <>
          <WaveformBar
            peaks={candidate.peaks}
            progress={isActive ? progress : 0}
            label={`Seek version ${displayBadge}`}
            onSeek={onSeek}
          />
          <div className="version-card-footer">
            <div className="play-cluster">
              <button
                type="button"
                className={`play-circle${isPlaying ? " playing" : ""}`}
                aria-label={playAriaLabel}
                onClick={(e) => {
                  e.stopPropagation();
                  onPlayPause();
                }}
              >
                {isPlaying ? (
                  <Pause size={18} aria-hidden="true" />
                ) : (
                  <Play size={18} aria-hidden="true" />
                )}
              </button>

              {levelMatchEnabled && (
                <span className="hint-text">{t("studio.levelMatched")}</span>
              )}

              {candidate.status === "from_cache" && (
                <button
                  type="button"
                  className="link-btn"
                  onClick={(e) => {
                    e.stopPropagation();
                    onRemake();
                  }}
                >
                  {t("studio.makeNewOne")}
                </button>
              )}
            </div>

            <div className="card-action-group">
              {isChosen && (
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={(e) => {
                    e.stopPropagation();
                    onOpenExport();
                  }}
                >
                  <Download size={15} aria-hidden="true" />
                  <span>{t("studio.exportBtn")}</span>
                </button>
              )}
              <button
                type="button"
                className={`btn btn-sm${isChosen ? " btn-solid-primary" : " btn-primary"}`}
                onClick={(e) => {
                  e.stopPropagation();
                  onChoose();
                }}
              >
                {isChosen && <Check size={15} aria-hidden="true" />}
                <span>
                  {isChosen ? t("studio.chosen") : t("studio.useThisOne")}
                </span>
              </button>
            </div>
          </div>
        </>
      )}
    </section>
  );
};
