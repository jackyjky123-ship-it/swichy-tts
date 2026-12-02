import React, { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  FolderOpen,
  History,
  RotateCcw,
  Search,
  Trash2,
  X,
} from "lucide-react";
import type { GenerationSummary } from "../api/types";

interface HistoryViewProps {
  items: GenerationSummary[];
  onGoToStudio: () => void;
  onOpenGeneration: (id: string) => void;
  onResumeGeneration: (id: string) => void;
  onDeleteGeneration: (id: string) => void;
}

export const HistoryView: React.FC<HistoryViewProps> = ({
  items,
  onGoToStudio,
  onOpenGeneration,
  onResumeGeneration,
  onDeleteGeneration,
}) => {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const filteredItems = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items.filter(
      (item) =>
        item.title.toLowerCase().includes(q) ||
        item.detected_language.toLowerCase().includes(q)
    );
  }, [items, query]);

  return (
    <div className="view-stack">
      <div className="view-header">
        <div className="view-title-group">
          <h2 className="view-title">{t("history.title")}</h2>
          <span className="chip tabular-nums">
            {t("history.count", { count: items.length })}
          </span>
        </div>
        <span className="hint-text">{t("history.deleteNote")}</span>
      </div>

      {items.length > 0 && (
        <div className="search-bar-wrap">
          <Search
            size={16}
            className="search-bar-icon"
            aria-hidden="true"
          />
          <input
            type="search"
            className="text-field search-input"
            aria-label={t("history.searchPlaceholder")}
            placeholder={t("history.searchPlaceholder")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          {query && (
            <button
              type="button"
              className="search-clear-btn"
              aria-label={t("history.clearSearch")}
              onClick={() => setQuery("")}
            >
              <X size={15} aria-hidden="true" />
            </button>
          )}
        </div>
      )}

      {items.length === 0 ? (
        <div className="empty-compare-box">
          <div className="empty-compare-icon" aria-hidden="true">
            <History size={22} />
          </div>
          <p className="empty-compare-title">{t("history.empty")}</p>
          <div style={{ marginTop: 12 }}>
            <button
              type="button"
              className="btn btn-primary"
              onClick={onGoToStudio}
            >
              {t("history.goToStudio")}
            </button>
          </div>
        </div>
      ) : filteredItems.length === 0 ? (
        <div className="empty-compare-box">
          <p className="empty-compare-title">{t("history.noResults")}</p>
          <div style={{ marginTop: 12 }}>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => setQuery("")}
            >
              {t("history.clearSearch")}
            </button>
          </div>
        </div>
      ) : (
        <div className="history-list">
          {filteredItems.map((item) => {
            const isConfirming = confirmDeleteId === item.id;
            return (
              <div key={item.id} className="history-item">
                <div className="history-item-main">
                  <div
                    lang={item.detected_language === "khmer" ? "km" : "en"}
                    className="history-item-title"
                  >
                    {item.title}
                  </div>
                  <div className="history-item-meta">
                    <span className="chip tabular-nums">
                      {new Date(item.created_at).toLocaleString()}
                    </span>
                    {item.chosen_slot && (
                      <span className="chip chip-accent">
                        {t("studio.chosen")}: {item.chosen_slot.toUpperCase()}
                      </span>
                    )}
                    {item.has_interrupted && (
                      <span className="chip chip-warning">
                        {t("studio.interrupted")}
                      </span>
                    )}
                  </div>
                </div>

                <div className="history-item-actions">
                  {item.has_interrupted && (
                    <button
                      type="button"
                      className="btn btn-sm btn-primary"
                      onClick={() => onResumeGeneration(item.id)}
                    >
                      <RotateCcw size={15} aria-hidden="true" />
                      <span>{t("studio.resume")}</span>
                    </button>
                  )}
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => onOpenGeneration(item.id)}
                  >
                    <FolderOpen size={15} aria-hidden="true" />
                    <span>{t("history.openCompare")}</span>
                  </button>

                  {isConfirming ? (
                    <>
                      <button
                        type="button"
                        className="btn btn-sm btn-danger"
                        onClick={() => {
                          setConfirmDeleteId(null);
                          onDeleteGeneration(item.id);
                        }}
                      >
                        <Trash2 size={14} aria-hidden="true" />
                        <span>{t("history.confirmDelete")}</span>
                      </button>
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={() => setConfirmDeleteId(null)}
                      >
                        {t("studio.cancel")}
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="btn btn-sm"
                      aria-label={`Delete ${item.title}`}
                      onClick={() => setConfirmDeleteId(item.id)}
                    >
                      <Trash2 size={15} aria-hidden="true" />
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
