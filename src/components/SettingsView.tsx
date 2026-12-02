import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Copy,
  Cpu,
  ExternalLink,
  KeyRound,
  Loader2,
  RefreshCw,
  Sliders,
  Trash2,
} from "lucide-react";
import type { ApiKeyRecord, AppSettings, HealthStatus } from "../api/types";

interface SettingsViewProps {
  settings: AppSettings;
  edgeHealth: HealthStatus;
  keys: ApiKeyRecord[];
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onRecheckEdge: () => Promise<void>;
  onCopyDiagnostics: () => Promise<string>;
  onOpenExternalUrl: (url: string) => void;
  onSaveKey: (input: {
    nickname: string;
    project_label: string;
    model_id: string;
    raw_key: string;
  }) => Promise<{ keychainUnavailable: boolean; message?: string | null }>;
  onSetSessionOnly: () => Promise<void>;
  onUnlockVault: (pw: string) => Promise<void>;
  onTestKey: (id: string, khmerCheck?: boolean) => Promise<void>;
  onDeleteKey: (id: string) => Promise<void>;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  settings,
  edgeHealth,
  keys,
  onUpdateSettings,
  onRecheckEdge,
  onCopyDiagnostics,
  onOpenExternalUrl,
  onSaveKey,
  onSetSessionOnly,
  onUnlockVault,
  onTestKey,
  onDeleteKey,
}) => {
  const { t } = useTranslation();
  const [retentionDaysText, setRetentionDaysText] = useState(
    String(settings.retention_days)
  );
  const [recheckingEdge, setRecheckingEdge] = useState(false);
  const [copyStatus, setCopyStatus] = useState<"idle" | "copied" | "failed">(
    "idle"
  );

  const [nickname, setNickname] = useState("My Gemini Key");
  const [projectLabel, setProjectLabel] = useState("default");
  const [modelId, setModelId] = useState("gemini-3.8-flash-tts");
  const [rawKey, setRawKey] = useState("");
  const [savingKey, setSavingKey] = useState(false);
  const [testingKeyId, setTestingKeyId] = useState<string | null>(null);
  const [confirmDeleteKeyId, setConfirmDeleteKeyId] = useState<string | null>(
    null
  );

  const [needVaultChoice, setNeedVaultChoice] = useState(false);
  const [vaultPw, setVaultPw] = useState("");
  const [vaultBusy, setVaultBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setRetentionDaysText(String(settings.retention_days));
  }, [settings.retention_days]);

  const commitRetentionDays = () => {
    const parsed = parseInt(retentionDaysText, 10);
    const clamped = Number.isNaN(parsed)
      ? 30
      : Math.min(365, Math.max(1, parsed));
    setRetentionDaysText(String(clamped));
    if (clamped !== settings.retention_days) {
      void onUpdateSettings({ ...settings, retention_days: clamped });
    }
  };

  const handleAddKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!rawKey.trim() || savingKey) return;
    setError(null);
    setSavingKey(true);
    try {
      const res = await onSaveKey({
        nickname: nickname.trim() || "My Gemini Key",
        project_label: projectLabel.trim() || "default",
        model_id: modelId.trim() || "gemini-3.8-flash-tts",
        raw_key: rawKey.trim(),
      });
      if (res.keychainUnavailable) {
        setNeedVaultChoice(true);
      } else {
        setRawKey("");
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setSavingKey(false);
    }
  };

  const handleTest = async (id: string, khmerCheck: boolean) => {
    setError(null);
    setTestingKeyId(id);
    try {
      await onTestKey(id, khmerCheck);
    } catch (err) {
      setError(String(err));
    } finally {
      setTestingKeyId(null);
    }
  };

  return (
    <div className="view-stack">
      <h2 className="view-title">{t("settings.title")}</h2>

      <section className="settings-card">
        <h3 className="settings-card-title">
          <Sliders size={17} aria-hidden="true" />
          <span>{t("settings.general")}</span>
        </h3>

        <div className="settings-grid">
          <div className="field-group">
            <label className="field-label" htmlFor="set-ui-lang">
              {t("settings.uiLanguage")}
            </label>
            <select
              id="set-ui-lang"
              className="select-input"
              value={settings.ui_language}
              onChange={(e) =>
                void onUpdateSettings({
                  ...settings,
                  ui_language: e.target.value,
                })
              }
            >
              <option value="en">English</option>
              <option value="km">ភាសាខ្មែរ (Khmer)</option>
            </select>
          </div>

          <div className="field-group">
            <label className="field-label" htmlFor="set-retention">
              {t("settings.retentionDays")}
            </label>
            <input
              id="set-retention"
              type="number"
              min={1}
              max={365}
              className="text-field tabular-nums"
              value={retentionDaysText}
              onChange={(e) => setRetentionDaysText(e.target.value)}
              onBlur={commitRetentionDays}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  commitRetentionDays();
                }
              }}
            />
          </div>
        </div>

        <div className="settings-toggles">
          <label className="toggle-label">
            <input
              type="checkbox"
              className="toggle-checkbox"
              checked={settings.level_match_enabled}
              onChange={(e) =>
                void onUpdateSettings({
                  ...settings,
                  level_match_enabled: e.target.checked,
                })
              }
            />
            <span>{t("settings.levelMatch")}</span>
          </label>

          <label className="toggle-label">
            <input
              type="checkbox"
              className="toggle-checkbox"
              checked={settings.strip_zwsp}
              onChange={(e) =>
                void onUpdateSettings({
                  ...settings,
                  strip_zwsp: e.target.checked,
                })
              }
            />
            <span>{t("settings.stripZwsp")}</span>
          </label>
        </div>
      </section>

      <section className="settings-card">
        <h3 className="settings-card-title">
          <Cpu size={17} aria-hidden="true" />
          <span>{t("settings.edgeSection")}</span>
        </h3>
        <p className="settings-subnote">{t("settings.edgeDisclosure")}</p>

        <div className="composer-meta-group" style={{ marginBottom: 12 }}>
          <span className={`chip${edgeHealth.ok ? " chip-accent" : " chip-warning"}`}>
            {edgeHealth.ok ? t("settings.edgeReady") : edgeHealth.message}
          </span>
          {edgeHealth.edge_tts_version && (
            <span className="chip tabular-nums">
              edge-tts {edgeHealth.edge_tts_version}
            </span>
          )}
          {edgeHealth.helper_version && (
            <span className="chip tabular-nums">
              helper {edgeHealth.helper_version}
            </span>
          )}
        </div>

        <div className="banner-actions">
          <button
            type="button"
            className="btn btn-sm"
            disabled={recheckingEdge}
            onClick={async () => {
              setRecheckingEdge(true);
              try {
                await onRecheckEdge();
              } finally {
                setRecheckingEdge(false);
              }
            }}
          >
            <RefreshCw
              size={15}
              className={recheckingEdge ? "spin" : undefined}
              aria-hidden="true"
            />
            <span>
              {recheckingEdge
                ? t("settings.rechecking")
                : t("settings.recheckEdge")}
            </span>
          </button>

          <button
            type="button"
            className="btn btn-sm"
            onClick={() =>
              onOpenExternalUrl("https://pypi.org/project/edge-tts/")
            }
          >
            <ExternalLink size={15} aria-hidden="true" />
            <span>{t("settings.checkHelperUpdate")}</span>
          </button>

          <button
            type="button"
            className="btn btn-sm"
            onClick={async () => {
              try {
                const diag = await onCopyDiagnostics();
                if (!navigator.clipboard?.writeText) {
                  throw new Error("Clipboard unavailable");
                }
                await navigator.clipboard.writeText(diag);
                setCopyStatus("copied");
              } catch {
                setCopyStatus("failed");
              }
              window.setTimeout(() => setCopyStatus("idle"), 2000);
            }}
          >
            <Copy size={15} aria-hidden="true" />
            <span>
              {copyStatus === "copied"
                ? t("settings.copied")
                : copyStatus === "failed"
                ? t("settings.copyFailed")
                : t("settings.copyDiagnostics")}
            </span>
          </button>
        </div>
      </section>

      <section className="settings-card">
        <h3 className="settings-card-title">
          <KeyRound size={17} aria-hidden="true" />
          <span>{t("settings.geminiSection")}</span>
        </h3>
        <p className="privacy-callout">{t("firstRun.privacyWarning")}</p>

        {keys.length > 0 && (
          <div className="key-list">
            {keys.map((k) => {
              const isTesting = testingKeyId === k.id;
              const isConfirmingRemove = confirmDeleteKeyId === k.id;
              return (
                <div key={k.id} className="key-card">
                  <div className="key-card-info">
                    <div className="key-card-title">
                      <KeyRound size={14} aria-hidden="true" />
                      <span>
                        {k.nickname} ({k.masked_preview})
                      </span>
                    </div>
                    <div className="key-card-meta">
                      {t("settings.projectLabel")}: {k.project_label} ·{" "}
                      {t("settings.modelId")}: {k.model_id}
                      {k.last_test_message ? ` · ${k.last_test_message}` : ""}
                    </div>
                  </div>

                  <div className="banner-actions">
                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={isTesting}
                      onClick={() => void handleTest(k.id, false)}
                    >
                      {isTesting ? (
                        <Loader2 size={14} className="spin" aria-hidden="true" />
                      ) : null}
                      <span>
                        {isTesting
                          ? t("settings.testingKey")
                          : t("settings.testKey")}
                      </span>
                    </button>

                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={isTesting}
                      onClick={() => void handleTest(k.id, true)}
                    >
                      <span>{t("settings.testKhmerClip")}</span>
                    </button>

                    {isConfirmingRemove ? (
                      <>
                        <button
                          type="button"
                          className="btn btn-sm btn-danger"
                          onClick={async () => {
                            setConfirmDeleteKeyId(null);
                            await onDeleteKey(k.id);
                          }}
                        >
                          <Trash2 size={14} aria-hidden="true" />
                          <span>{t("settings.confirmRemove")}</span>
                        </button>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => setConfirmDeleteKeyId(null)}
                        >
                          {t("studio.cancel")}
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={() => setConfirmDeleteKeyId(k.id)}
                      >
                        <Trash2 size={14} aria-hidden="true" />
                        <span>{t("settings.removeKey")}</span>
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}

        {needVaultChoice && (
          <div className="vault-box">
            <p className="vault-title">{t("settings.vaultTitle")}</p>
            <div className="vault-actions">
              <button
                type="button"
                className="btn btn-sm"
                disabled={vaultBusy}
                onClick={async () => {
                  setError(null);
                  setVaultBusy(true);
                  try {
                    await onSetSessionOnly();
                    setNeedVaultChoice(false);
                    await onSaveKey({
                      nickname: nickname.trim() || "My Gemini Key",
                      project_label: projectLabel.trim() || "default",
                      model_id: modelId.trim() || "gemini-3.8-flash-tts",
                      raw_key: rawKey.trim(),
                    });
                    setRawKey("");
                  } catch (err) {
                    setError(String(err));
                  } finally {
                    setVaultBusy(false);
                  }
                }}
              >
                {t("settings.vaultSessionOnly")}
              </button>

              <input
                type="password"
                className="text-field"
                style={{ maxWidth: 210 }}
                aria-label={t("settings.vaultPasswordPlaceholder")}
                placeholder={t("settings.vaultPasswordPlaceholder")}
                value={vaultPw}
                onChange={(e) => setVaultPw(e.target.value)}
              />

              <button
                type="button"
                className="btn btn-sm btn-solid-primary"
                disabled={vaultBusy}
                onClick={async () => {
                  if (!vaultPw.trim()) {
                    setError(t("settings.vaultPasswordRequired"));
                    return;
                  }
                  setError(null);
                  setVaultBusy(true);
                  try {
                    await onUnlockVault(vaultPw);
                    setNeedVaultChoice(false);
                    await onSaveKey({
                      nickname: nickname.trim() || "My Gemini Key",
                      project_label: projectLabel.trim() || "default",
                      model_id: modelId.trim() || "gemini-3.8-flash-tts",
                      raw_key: rawKey.trim(),
                    });
                    setRawKey("");
                    setVaultPw("");
                  } catch (err) {
                    setError(String(err));
                  } finally {
                    setVaultBusy(false);
                  }
                }}
              >
                {t("settings.vaultEncrypt")}
              </button>
            </div>
          </div>
        )}

        <form onSubmit={handleAddKey} className="key-form-grid">
          <div className="field-group">
            <label className="field-label" htmlFor="key-nick">
              {t("settings.nickname")}
            </label>
            <input
              id="key-nick"
              className="text-field"
              value={nickname}
              onChange={(e) => setNickname(e.target.value)}
            />
          </div>
          <div className="field-group">
            <label className="field-label" htmlFor="key-proj">
              {t("settings.projectLabel")}
            </label>
            <input
              id="key-proj"
              className="text-field"
              value={projectLabel}
              onChange={(e) => setProjectLabel(e.target.value)}
            />
          </div>
          <div className="field-group">
            <label className="field-label" htmlFor="key-model">
              {t("settings.modelId")}
            </label>
            <input
              id="key-model"
              className="text-field"
              value={modelId}
              onChange={(e) => setModelId(e.target.value)}
            />
          </div>
          <div className="field-group">
            <label className="field-label" htmlFor="key-secret">
              {t("settings.apiKey")}
            </label>
            <input
              id="key-secret"
              type="password"
              className="text-field"
              placeholder="AIza..."
              value={rawKey}
              onChange={(e) => setRawKey(e.target.value)}
            />
          </div>
          <button
            type="submit"
            className="btn btn-solid-primary"
            disabled={!rawKey.trim() || savingKey}
          >
            {savingKey && (
              <Loader2 size={15} className="spin" aria-hidden="true" />
            )}
            <span>
              {savingKey ? t("settings.saving") : t("settings.addKey")}
            </span>
          </button>
        </form>

        {error && (
          <p className="inline-error" role="alert">
            {error}
          </p>
        )}
      </section>
    </div>
  );
};
