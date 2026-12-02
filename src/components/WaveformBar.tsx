import React from "react";

interface WaveformBarProps {
  peaks: number[];
  progress: number;
  disabled?: boolean;
  label: string;
  onSeek: (fraction: number) => void;
}

export const WaveformBar: React.FC<WaveformBarProps> = ({
  peaks,
  progress,
  disabled,
  label,
  onSeek,
}) => {
  const bars =
    peaks.length > 0
      ? peaks
      : Array.from({ length: 48 }, (_, i) => 0.25 + ((i * 7) % 5) * 0.14);

  const handleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    e.stopPropagation();
    if (disabled) return;
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return;
    const frac = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    onSeek(frac);
  };

  const pct = Math.round(progress * 100);

  return (
    <div
      className="waveform"
      role="slider"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct}
      aria-valuetext={`${pct}%`}
      tabIndex={disabled ? -1 : 0}
      onClick={handleClick}
      onKeyDown={(e) => {
        if (disabled) return;
        if (e.key === "ArrowRight") {
          e.preventDefault();
          onSeek(Math.min(1, progress + 0.05));
        } else if (e.key === "ArrowLeft") {
          e.preventDefault();
          onSeek(Math.max(0, progress - 0.05));
        } else if (e.key === "Home") {
          e.preventDefault();
          onSeek(0);
        } else if (e.key === "End") {
          e.preventDefault();
          onSeek(1);
        }
      }}
    >
      {bars.map((p, idx) => {
        const barFrac = (idx + 0.5) / bars.length;
        const played = !disabled && barFrac <= progress;
        const heightPct = Math.round(Math.max(18, Math.min(100, p * 100)));
        return (
          <div
            key={idx}
            className={`waveform-bar${played ? " played" : ""}`}
            style={{ height: `${heightPct}%` }}
          />
        );
      })}
    </div>
  );
};
