import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown } from "lucide-react";

export interface SelectOption<T extends string = string> {
  value: T;
  label: string;
  sublabel?: string;
}

interface MonoSelectProps<T extends string = string> {
  value: T;
  options: Array<SelectOption<T>>;
  onChange: (value: T) => void;
  ariaLabel?: string;
  disabled?: boolean;
  compact?: boolean;
  align?: "left" | "right";
  minWidth?: number;
  maxWidth?: number;
  placeholder?: string;
}

export function MonoSelect<T extends string = string>({
  value,
  options,
  onChange,
  ariaLabel,
  disabled = false,
  compact = false,
  align = "left",
  minWidth,
  maxWidth,
  placeholder = "--",
}: MonoSelectProps<T>) {
  const [open, setOpen] = useState(false);
  const [focusIdx, setFocusIdx] = useState(0);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  const selected = options.find((o) => o.value === value);

  useEffect(() => {
    if (!open) return;
    function onDocDown(e: MouseEvent) {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    document.addEventListener("mousedown", onDocDown);
    return () => document.removeEventListener("mousedown", onDocDown);
  }, [open]);

  function openMenu() {
    if (disabled) return;
    const idx = Math.max(
      0,
      options.findIndex((o) => o.value === value)
    );
    setFocusIdx(idx);
    setOpen((o) => !o);
  }

  return (
    <div
      className="mono-select-wrap"
      ref={wrapRef}
      style={{ minWidth, maxWidth }}
    >
      <button
        type="button"
        className={`mono-select-trigger ${compact ? "mono-select-trigger--compact" : ""}`}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        disabled={disabled}
        onClick={openMenu}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            if (!open) {
              openMenu();
              return;
            }
            const delta = e.key === "ArrowDown" ? 1 : -1;
            setFocusIdx((i) => (i + delta + options.length) % Math.max(1, options.length));
          } else if (e.key === "Enter" && open) {
            e.preventDefault();
            const opt = options[focusIdx];
            if (opt) onChange(opt.value);
            setOpen(false);
          } else if (e.key === "Escape" && open) {
            e.preventDefault();
            setOpen(false);
          }
        }}
      >
        <span className="mono-select-value">{selected?.label ?? placeholder}</span>
        <ChevronDown size={12} strokeWidth={1.75} className="mono-select-chevron" data-open={open} />
      </button>

      {open && (
        <div
          className={`mono-select-menu ${align === "right" ? "mono-select-menu--right" : ""}`}
          role="listbox"
        >
          {options.map((opt, idx) => {
            const isSelected = opt.value === value;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={isSelected}
                className="mono-select-option"
                data-selected={isSelected}
                data-focused={idx === focusIdx}
                onMouseEnter={() => setFocusIdx(idx)}
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
              >
                <span className="mono-select-opt-text">
                  <span>{opt.label}</span>
                  {opt.sublabel && <span className="mono-select-opt-sub">{opt.sublabel}</span>}
                </span>
                {isSelected && <Check size={12} strokeWidth={2} />}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
