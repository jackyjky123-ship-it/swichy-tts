import React, { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { CheckCircle2, FolderOpen, Loader2, X } from "lucide-react";
import type { CandidateSlot, ExportFormat } from "../api/types";
import { getBridge } from "../api/bridge";

interface ExportModalProps {
  generationId: string;
  slot: CandidateSlot;
  sourceText: string;
  onClose: () => void;
}

export const ExportModal: React.FC<ExportModalProps> = ({
  generationId,
  slot,
  sourceText,
  onClose,
}) => {
  const { t } = useTranslation();
  const bridge = getBridge();
  const formatRef = useRef<HTMLSelectElement | null>(null);
  const [format, setFormat] = useState<ExportFormat>("mp3");
  const [filename, setFilename] = useState("swichy_audio");
  const [saving, setSaving] = useState(false);
  const [savedPath, setSavedPath] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    formatRef.current?.focus();
  }, []);

  useEffect(() => {
    void bridge
      .proposeFilename(sourceText)
      .then(setFilename)
      .catch(() => {});
  }, [sourceText, bridge]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        if (!saving) {
          onClose();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose, saving]);

  const handleSave = async () => {
    const cleanName = filename.trim();
    if (!cleanName) {
      setError(t("export.filenameRequired"));
      return;
    }
    setError(null);
    setSaving(true);
    try {
      const target = await bridge.openSaveDialog(cleanName, format);
      if (!target) {
        setSaving(false);
        return;
      }
      const out = await bridge.exportCandidate(
        generationId,
        slot,
        format,
        target,
        true
      );
      setSavedPath(out);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      className="modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-label={t("export.title")}
      onClick={(e) => {
        if (e.target === e.currentTarget && !saving) {
          onClose();
        }
      }}
    >
      <div className="modal-card">
        <div className="modal-header">
          <h2 className="modal-title">{t("export.title")}</h2>
          <button
            type="button"
            className="btn btn-sm"
            aria-label={t("export.close")}
            disabled={saving}
            onClick={onClose}
          >
            <X size={18} aria-hidden="true" />
          </button>
        </div>

        <div className="field-group" style={{ marginBottom: 14 }}>
          <label className="field-label" htmlFor="export-format">
            {t("export.format")}
          </label>
          <select
            ref={formatRef}
            id="export-format"
            className="select-input"
            value={format}
            onChange={(e) => setFormat(e.target.value as ExportFormat)}
          >
            <option value="mp3">{t("export.mp3Option")}</option>
            <option value="wav">{t("export.wavOption")}</option>
          </select>
        </div>

        <div className="field-group" style={{ marginBottom: 14 }}>
          <label className="field-label" htmlFor="export-filename">
            {t("export.filename")}
          </label>
          <div className="filename-input-row">
            <input
              id="export-filename"
              className="text-field"
              value={filename}
              onChange={(e) => setFilename(e.target.value)}
            />
            <span className="ext-badge">.{format}</span>
          </div>
        </div>

        {error && (
          <p className="inline-error" role="alert">
            {error}
          </p>
        )}

        {savedPath ? (
          <div className="export-success-box">
            <div className="export-success-header">
              <CheckCircle2
                size={18}
                className="status-icon-success"
                aria-hidden="true"
              />
              <span>{t("export.saved", { path: savedPath })}</span>
            </div>
            <div className="modal-actions-between" style={{ marginTop: 0 }}>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => void bridge.revealInFolder(savedPath)}
              >
                <FolderOpen size={15} aria-hidden="true" />
                <span>{t("export.showInFolder")}</span>
              </button>
              <button
                type="button"
                className="btn btn-sm btn-solid-primary"
                onClick={onClose}
              >
                {t("export.done")}
              </button>
            </div>
          </div>
        ) : (
          <div className="modal-actions">
            <button
              type="button"
              className="btn"
              disabled={saving}
              onClick={onClose}
            >
              {t("studio.cancel")}
            </button>
            <button
              type="button"
              className="btn btn-solid-primary"
              disabled={saving || !filename.trim()}
              onClick={() => void handleSave()}
            >
              {saving && (
                <Loader2 size={15} className="spin" aria-hidden="true" />
              )}
              <span>
                {saving ? t("export.saving") : t("export.saveAs")}
              </span>
            </button>
          </div>
        )}
      </div>
    </div>
  );
};
