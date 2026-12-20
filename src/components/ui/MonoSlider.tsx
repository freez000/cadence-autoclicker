import { useRef } from "react";

interface MonoSliderProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (value: number) => void;
  ariaLabel?: string;
  disabled?: boolean;
}

export function MonoSlider({
  value,
  min,
  max,
  step = 1,
  onChange,
  ariaLabel,
  disabled = false,
}: MonoSliderProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const clamped = Math.min(max, Math.max(min, value));
  const pct = max > min ? ((clamped - min) / (max - min)) * 100 : 0;

  function updateFromClientX(clientX: number) {
    if (!trackRef.current || disabled) return;
    const rect = trackRef.current.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    const raw = min + ratio * (max - min);
    const snapped = Math.round(raw / step) * step;
    const fixed = Number(snapped.toFixed(4));
    onChange(Math.min(max, Math.max(min, fixed)));
  }

  return (
    <div
      ref={trackRef}
      role="slider"
      tabIndex={disabled ? -1 : 0}
      aria-label={ariaLabel}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={clamped}
      aria-disabled={disabled}
      className="mono-slider"
      data-disabled={disabled}
      onPointerDown={(e) => {
        if (disabled) return;
        e.currentTarget.setPointerCapture?.(e.pointerId);
        updateFromClientX(e.clientX);
      }}
      onPointerMove={(e) => {
        if (e.buttons !== 1 || disabled) return;
        updateFromClientX(e.clientX);
      }}
      onKeyDown={(e) => {
        if (disabled) return;
        if (e.key === "ArrowRight" || e.key === "ArrowUp") {
          e.preventDefault();
          onChange(Math.min(max, Number((clamped + step).toFixed(4))));
        } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
          e.preventDefault();
          onChange(Math.max(min, Number((clamped - step).toFixed(4))));
        }
      }}
    >
      <div className="mono-slider-rail">
        <div className="mono-slider-fill" style={{ width: `${pct}%` }} />
        <div className="mono-slider-thumb" style={{ left: `${pct}%` }} />
      </div>
    </div>
  );
}
