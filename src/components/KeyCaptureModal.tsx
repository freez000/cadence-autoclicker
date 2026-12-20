import { useEffect } from "react";
import { CircleAlert, Command, X } from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import { domEventToVk, formatDomBindingLabel, isModifierCode } from "../lib/vkMap";
import type { CaptureRequest, HotkeyBinding } from "../types/cadence";

interface KeyCaptureModalProps {
  capture: CaptureRequest;
  conflictLabel: string | null;
  onCancel: () => void;
  onClear: () => void;
  onDomCapture: (binding: HotkeyBinding) => void;
  strings: I18nStrings;
}

export function KeyCaptureModal({
  capture,
  conflictLabel,
  onCancel,
  onClear,
  onDomCapture,
  strings,
}: KeyCaptureModalProps) {
  useEffect(() => {
    if (capture.mode === "none") return;

    // Reliable DOM keydown fallback while modal is focused (in case WH_KEYBOARD_LL is blocked).
    function handleKeyDown(e: KeyboardEvent) {
      e.preventDefault();
      e.stopPropagation();

      if (e.code === "Escape") {
        onCancel();
        return;
      }
      if (capture.mode === "pick_point") return;

      if (
        capture.mode === "hotkey" &&
        e.code === "Backspace" &&
        !e.ctrlKey &&
        !e.altKey &&
        !e.shiftKey
      ) {
        onClear();
        return;
      }
      if (isModifierCode(e.code)) return;

      const mapped = domEventToVk(e);
      if (!mapped) return;

      const useMods = capture.mode === "hotkey";
      onDomCapture({
        vk: mapped.vk,
        label: useMods
          ? formatDomBindingLabel(mapped.label, e.ctrlKey, e.altKey, e.shiftKey)
          : mapped.label,
        ctrl: useMods ? e.ctrlKey : false,
        alt: useMods ? e.altKey : false,
        shift: useMods ? e.shiftKey : false,
        is_mouse: false,
      });
    }

    window.addEventListener("keydown", handleKeyDown, { capture: true });
    return () => window.removeEventListener("keydown", handleKeyDown, { capture: true });
  }, [capture, onCancel, onClear, onDomCapture]);

  if (capture.mode === "none") return null;

  const isPoint = capture.mode === "pick_point";
  const isTarget = capture.mode === "target_key";

  return (
    <div className="modal-scrim" role="dialog" aria-modal="true">
      <div className="modal-card">
        <div className="modal-header">
          <span className="row-inline">
            <Command size={14} strokeWidth={1.75} />
            <span>
              {isPoint
                ? strings.pickPoint
                : isTarget
                ? strings.targetKey
                : strings.hotkey}
            </span>
          </span>
          <button type="button" className="icon-btn" onClick={onCancel} aria-label={strings.cancel}>
            <X size={14} strokeWidth={1.75} />
          </button>
        </div>

        <div className="modal-body">
          <div style={{ fontSize: 13.5, fontWeight: 500, color: "var(--ink-peak)" }}>
            {isPoint
              ? strings.capturePointHint
              : isTarget
              ? strings.captureTargetTitle
              : strings.captureTitle}
          </div>

          <div
            className="keycap-pill"
            style={{ height: 34, padding: "0 16px", fontSize: 12, borderColor: "#FFFFFF" }}
          >
            ...
          </div>

          {conflictLabel && (
            <div className="row-inline" style={{ fontSize: 11.5, color: "var(--ink-peak)" }}>
              <CircleAlert size={13} strokeWidth={1.75} />
              <span>
                {strings.conflictWarn}: {conflictLabel}
              </span>
            </div>
          )}
        </div>

        <div className="modal-footer">
          <button type="button" className="btn btn-sm" onClick={onCancel}>
            ESC / {strings.cancel}
          </button>
          {capture.mode === "hotkey" && (
            <button type="button" className="btn btn-sm" onClick={onClear}>
              BKSP / {strings.clear}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
