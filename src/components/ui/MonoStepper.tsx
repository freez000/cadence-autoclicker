import { Minus, Plus } from "lucide-react";

interface MonoStepperProps {
  value: number;
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
  width?: number;
  disabled?: boolean;
  ariaLabel?: string;
  onChange: (value: number) => void;
}

export function MonoStepper({
  value,
  min = 0,
  max = 999999,
  step = 1,
  unit,
  width = 112,
  disabled = false,
  ariaLabel,
  onChange,
}: MonoStepperProps) {
  function commit(next: number) {
    if (!Number.isFinite(next)) return;
    onChange(Math.min(max, Math.max(min, Number(next.toFixed(2)))));
  }

  return (
    <div className="mono-stepper" data-disabled={disabled} style={{ width }}>
      <button
        type="button"
        className="mono-stepper-btn"
        disabled={disabled || value <= min}
        aria-label="Decrease"
        onClick={() => commit(value - step)}
      >
        <Minus size={11} strokeWidth={2} />
      </button>
      <input
        type="text"
        inputMode="decimal"
        className="mono-stepper-input"
        aria-label={ariaLabel}
        disabled={disabled}
        value={String(value)}
        onChange={(e) => {
          const parsed = Number(e.target.value.replace(",", "."));
          if (e.target.value === "" || Number.isNaN(parsed)) return;
          commit(parsed);
        }}
      />
      {unit && <span className="mono-stepper-unit">{unit}</span>}
      <button
        type="button"
        className="mono-stepper-btn"
        disabled={disabled || value >= max}
        aria-label="Increase"
        onClick={() => commit(value + step)}
      >
        <Plus size={11} strokeWidth={2} />
      </button>
    </div>
  );
}
