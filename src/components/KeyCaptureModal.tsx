import { CircleAlert, Command, X } from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import type { CaptureRequest } from "../types/cadence";

interface KeyCaptureModalProps {
  capture: CaptureRequest;
  conflictLabel: string | null;
  onCancel: () => void;
  onClear: () => void;
  strings: I18nStrings;
}

export function KeyCaptureModal({
  capture,
  conflictLabel,
  onCancel,
  onClear,
  strings,
}: KeyCaptureModalProps) {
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
