import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, CheckCircle2, Loader2 } from "lucide-react";
import type { HealthStatus } from "../api/types";

interface FirstRunModalProps {
  uiLanguage: string;
  edgeHealth: HealthStatus;
  onChangeLanguage: (lang: "en" | "km") => void;
  onSaveKey: (input: {
    nickname: string;
    project_label: string;
    model_id: string;
    raw_key: string;
  }) => Promise<{ keychainUnavailable: boolean; message?: string | null }>;
  onComplete: () => void;
}

export const FirstRunModal: React.FC<FirstRunModalProps> = ({
  uiLanguage,
  edgeHealth,
  onChangeLanguage,
  onSaveKey,
  onComplete,
}) => {
  const { t } = useTranslation();
  const [rawKey, setRawKey] = useState("");
  const [projectLabel, setProjectLabel] = useState("default");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [keychainNotice, setKeychainNotice] = useState<string | null>(null);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const handleFinish = async () => {
    setError(null);
    setKeychainNotice(null);
    if (rawKey.trim()) {
      setSaving(true);
      try {
        const res = await onSaveKey({
          nickname: "My Gemini Key",
          project_label: projectLabel.trim() || "default",
          model_id: "gemini-3.8-flash-tts",
          raw_key: rawKey.trim(),
        });
        if (res.keychainUnavailable) {
          setKeychainNotice(
            res.message || t("firstRun.keychainUnavailableNotice")
          );
          setSaving(false);
          return;
        }
      } catch (e) {
        setError(String(e));
        setSaving(false);
        return;
      }
      setSaving(false);
    }
    onComplete();
  };

  return (
    <div
      className="modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-label={t("firstRun.title")}
    >
      <div className="modal-card">
        <div className="modal-header" style={{ marginBottom: 6 }}>
          <h2 className="modal-title">{t("firstRun.title")}</h2>
        </div>
        <p className="settings-subnote" style={{ marginBottom: 16 }}>
          {t("firstRun.subtitle")}
        </p>

        <div style={{ marginBottom: 16 }}>
          <div className="field-label" style={{ marginBottom: 8 }}>
            {t("firstRun.pickLanguage")}
          </div>
          <div className="banner-actions">
            <button
              type="button"
              className={`btn btn-sm${uiLanguage === "en" ? " btn-solid-primary" : ""}`}
              onClick={() => onChangeLanguage("en")}
            >
              English
            </button>
            <button
              type="button"
              className={`btn btn-sm khmer-text${uiLanguage === "km" ? " btn-solid-primary" : ""}`}
              lang="km"
              onClick={() => onChangeLanguage("km")}
            >
              ភាសាខ្មែរ (Khmer)
            </button>
          </div>
        </div>

        <div style={{ marginBottom: 16 }}>
          <div className="field-label" style={{ marginBottom: 8 }}>
            {t("firstRun.edgeCheck")}
          </div>
          <div className="status-box">
            {edgeHealth.ok ? (
              <CheckCircle2
                size={17}
                className="status-icon-success"
                aria-hidden="true"
              />
            ) : (
              <AlertTriangle
                size={17}
                className="status-icon-warning"
                aria-hidden="true"
              />
            )}
            <span>
              {edgeHealth.ok
                ? t("firstRun.edgeReady")
                : t("firstRun.edgeError")}
            </span>
          </div>
        </div>

        <div style={{ marginBottom: 16 }}>
          <div className="field-label" style={{ marginBottom: 4 }}>
            {t("firstRun.geminiOptional")}
          </div>
          <p className="settings-subnote" style={{ marginBottom: 10 }}>
            {t("firstRun.geminiExplain")}
          </p>

          <div className="field-group" style={{ marginBottom: 8 }}>
            <label className="sr-only" htmlFor="first-run-api-key">
              {t("firstRun.apiKeyLabel")}
            </label>
            <input
              id="first-run-api-key"
              type="password"
              className="text-field"
              placeholder="AIza..."
              value={rawKey}
              onChange={(e) => setRawKey(e.target.value)}
            />
          </div>

          {rawKey.trim() && (
            <div className="field-group" style={{ marginBottom: 8 }}>
              <label className="sr-only" htmlFor="first-run-project-label">
                {t("firstRun.projectLabel")}
              </label>
              <input
                id="first-run-project-label"
                type="text"
                className="text-field"
                placeholder={t("firstRun.projectLabel")}
                value={projectLabel}
                onChange={(e) => setProjectLabel(e.target.value)}
              />
            </div>
          )}

          <p className="privacy-callout" style={{ marginBottom: 0 }}>
            {t("firstRun.privacyWarning")}
          </p>
        </div>

        {keychainNotice && (
          <div className="notice-banner" role="status">
            <span className="banner-text">{keychainNotice}</span>
            <button
              type="button"
              className="btn btn-sm btn-solid-primary"
              onClick={onComplete}
            >
              {t("firstRun.finish")}
            </button>
          </div>
        )}

        {error && (
          <p className="inline-error" role="alert">
            {error}
          </p>
        )}

        <div className="modal-actions-between">
          <button
            type="button"
            className="btn"
            disabled={saving}
            onClick={onComplete}
          >
            {t("firstRun.skip")}
          </button>
          <button
            type="button"
            className="btn btn-solid-primary"
            disabled={saving}
            onClick={() => void handleFinish()}
          >
            {saving && (
              <Loader2 size={15} className="spin" aria-hidden="true" />
            )}
            <span>
              {saving ? t("settings.saving") : t("firstRun.finish")}
            </span>
          </button>
        </div>
      </div>
    </div>
  );
};
