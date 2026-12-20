import type { CSSProperties } from "react";

interface ToggleSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: string;
  disabled?: boolean;
  style?: CSSProperties;
}

export function ToggleSwitch({
  checked,
  onChange,
  label,
  disabled = false,
  style,
}: ToggleSwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      className="mono-switch-row"
      style={style}
      onClick={() => {
        if (!disabled) onChange(!checked);
      }}
    >
      <span className="mono-switch" data-checked={checked}>
        <span className="mono-switch-thumb" />
      </span>
      {label && <span className="mono-switch-label">{label}</span>}
    </button>
  );
}
