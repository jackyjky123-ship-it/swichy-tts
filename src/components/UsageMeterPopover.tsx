import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, OctagonAlert } from "lucide-react";
import type { QuotaSnapshot } from "../api/types";

interface UsageMeterPopoverProps {
  quota: QuotaSnapshot | null;
  hasKey: boolean;
  onOpenKeySetup: () => void;
  onSetDailyLimit: (limit: number) => Promise<void>;
  onSetUsedCount: (used: number) => Promise<void>;
  onUseEdgeOnly: () => void;
  onOpenAiStudio: () => void;
  onOpenChange?: (open: boolean) => void;
}

export function formatCountdown(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return `${h}h ${m}m`;
}

export const UsageMeterPopover: React.FC<UsageMeterPopoverProps> = ({
  quota,
  hasKey,
  onOpenKeySetup,
  onSetDailyLimit,
  onSetUsedCount,
  onUseEdgeOnly,
  onOpenAiStudio,
  onOpenChange,
}) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [editingLimit, setEditingLimit] = useState(false);
  const [editingUsed, setEditingUsed] = useState(false);
  const [inputValue, setInputValue] = useState("");
  const [validationError, setValidationError] = useState<string | null>(null);

  const setPopoverOpen = (next: boolean) => {
    setOpen(next);
    onOpenChange?.(next);
    if (!next) {
      setEditingLimit(false);
      setEditingUsed(false);
      setValidationError(null);
    }
  };

  useEffect(() => {
    if (!open) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setPopoverOpen(false);
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open]);

  if (!hasKey || !quota) {
    return (
      <button
        type="button"
        className="usage-pill"
        onClick={onOpenKeySetup}
      >
        {t("meter.notConnected")}
      </button>
    );
  }

  const countdown = formatCountdown(quota.reset_in_seconds);
  const pillText =
    quota.daily_limit !== null
      ? t("meter.pill", {
          used: quota.used_today,
          limit: quota.daily_limit,
          countdown,
        })
      : t("meter.pillUnknown", {
          used: quota.used_today,
          countdown,
        });

  const pillClass =
    quota.state === "limit_reached"
      ? "usage-pill reached"
      : quota.is_low
      ? "usage-pill low"
      : "usage-pill";

  const sourceText =
    quota.source === "user_set"
      ? t("meter.sourceUser")
      : quota.source === "learned_from_error"
      ? t("meter.sourceLearned")
      : t("meter.sourceUnknown");

  const pct =
    quota.daily_limit && quota.daily_limit > 0
      ? Math.min(100, Math.round((quota.used_today / quota.daily_limit) * 100))
      : 0;

  return (
    <div className="usage-pill-wrap">
      <button
        type="button"
        className={pillClass}
        aria-expanded={open}
        aria-haspopup="dialog"
        onClick={() => setPopoverOpen(!open)}
      >
        {quota.state === "limit_reached" && (
          <OctagonAlert size={15} aria-hidden="true" />
        )}
        {quota.state === "under_limit" && quota.is_low && (
          <AlertTriangle size={15} aria-hidden="true" />
        )}
        <span>{pillText}</span>
        {quota.state === "under_limit" && quota.is_low && (
          <strong>· {t("meter.lowWarning")}</strong>
        )}
      </button>

      {open && (
        <>
          <div
            className="popover-backdrop"
            onClick={() => setPopoverOpen(false)}
          />
          <div
            className="meter-popover"
            role="dialog"
            aria-label="Gemini quota details"
          >
            {quota.state === "under_limit" && (
              <>
                <div className="meter-popover-header">
                  <strong>{t("meter.underLimit")}</strong>
                  {quota.is_low && (
                    <span className="meter-low-badge">
                      <AlertTriangle size={14} aria-hidden="true" />
                      {t("meter.lowWarning")}
                    </span>
                  )}
                </div>
                <div className="meter-popover-title">
                  {t("meter.requestsOf", {
                    used: quota.used_today,
                    limit: quota.daily_limit ?? 0,
                  })}
                </div>
                <div className="meter-bar-track">
                  <div
                    className={`meter-bar-fill${quota.is_low ? " low" : ""}`}
                    style={{ width: `${pct}%` }}
                  />
                </div>
              </>
            )}

            {quota.state === "limit_not_set" && (
              <>
                <strong>{t("meter.limitNotSet")}</strong>
                <div className="meter-popover-title">
                  {t("meter.requestsSoFar", { used: quota.used_today })}
                </div>
                <div className="meter-bar-track dashed" />
              </>
            )}

            {quota.state === "limit_reached" && (
              <>
                <strong>{t("meter.limitReached")}</strong>
                <div className="meter-popover-title">
                  {t("meter.requestsOf", {
                    used: quota.used_today,
                    limit: quota.daily_limit ?? quota.used_today,
                  })}
                </div>
                <div className="meter-bar-track">
                  <div
                    className="meter-bar-fill reached"
                    style={{ width: "100%" }}
                  />
                </div>
                <div className="meter-paused-note">
                  <OctagonAlert size={15} aria-hidden="true" />
                  <span>{t("meter.pausedUntilReset")}</span>
                </div>
              </>
            )}

            <div className="meter-meta">{sourceText}</div>
            <div className="meter-reset-time">
              {t("meter.resetsIn", { countdown })}
            </div>
            <div className="meter-meta" style={{ marginBottom: 12 }}>
              {t("meter.atYourTime", { time: quota.reset_local_hhmm })}
            </div>

            {editingUsed && (
              <form
                className="meter-inline-form"
                onSubmit={async (e) => {
                  e.preventDefault();
                  const val = parseInt(inputValue, 10);
                  if (Number.isNaN(val) || val < 0) {
                    setValidationError(t("meter.invalidNumber"));
                    return;
                  }
                  setValidationError(null);
                  await onSetUsedCount(val);
                  setEditingUsed(false);
                }}
              >
                <div className="meter-inline-row">
                  <input
                    type="number"
                    min={0}
                    className="text-field"
                    value={inputValue}
                    onChange={(e) => setInputValue(e.target.value)}
                    aria-label={t("meter.setUsedCount")}
                  />
                </div>
                {validationError && (
                  <p className="inline-error" role="alert">
                    {validationError}
                  </p>
                )}
                <div className="meter-inline-row" style={{ justifyContent: "flex-end" }}>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      setEditingUsed(false);
                      setValidationError(null);
                    }}
                  >
                    {t("meter.cancel")}
                  </button>
                  <button type="submit" className="btn btn-sm btn-solid-primary">
                    {t("meter.save")}
                  </button>
                </div>
              </form>
            )}

            {editingLimit && (
              <form
                className="meter-inline-form"
                onSubmit={async (e) => {
                  e.preventDefault();
                  const val = parseInt(inputValue, 10);
                  if (Number.isNaN(val) || val <= 0) {
                    setValidationError(t("meter.invalidNumber"));
                    return;
                  }
                  setValidationError(null);
                  await onSetDailyLimit(val);
                  setEditingLimit(false);
                }}
              >
                <div className="meter-inline-row">
                  <input
                    type="number"
                    min={1}
                    className="text-field"
                    value={inputValue}
                    onChange={(e) => setInputValue(e.target.value)}
                    aria-label={t("meter.setDailyLimit")}
                  />
                </div>
                {validationError && (
                  <p className="inline-error" role="alert">
                    {validationError}
                  </p>
                )}
                <div className="meter-inline-row" style={{ justifyContent: "flex-end" }}>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      setEditingLimit(false);
                      setValidationError(null);
                    }}
                  >
                    {t("meter.cancel")}
                  </button>
                  <button type="submit" className="btn btn-sm btn-solid-primary">
                    {t("meter.save")}
                  </button>
                </div>
              </form>
            )}

            <div className="meter-actions">
              {quota.state === "limit_reached" ? (
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => {
                    onUseEdgeOnly();
                    setPopoverOpen(false);
                  }}
                >
                  {t("studio.useEdgeOnly")}
                </button>
              ) : quota.state === "limit_not_set" ? (
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => {
                    setInputValue("20");
                    setValidationError(null);
                    setEditingLimit(true);
                    setEditingUsed(false);
                  }}
                >
                  {t("meter.setDailyLimit")}
                </button>
              ) : (
                <>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      setInputValue(String(quota.used_today));
                      setValidationError(null);
                      setEditingUsed(true);
                      setEditingLimit(false);
                    }}
                  >
                    {t("meter.setUsedCount")}
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      setInputValue(String(quota.daily_limit ?? 20));
                      setValidationError(null);
                      setEditingLimit(true);
                      setEditingUsed(false);
                    }}
                  >
                    {t("meter.changeDailyLimit")}
                  </button>
                </>
              )}

              <button
                type="button"
                className="btn btn-sm"
                onClick={onOpenAiStudio}
              >
                {t("meter.openAiStudio")}
              </button>
            </div>

            <div className="meter-footer">
              {t("meter.edgeToday", { count: quota.edge_generated_today })}
            </div>
          </div>
        </>
      )}
    </div>
  );
};
