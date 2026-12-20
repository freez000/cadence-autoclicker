import { useEffect, useRef, useState } from "react";
import { Check, Lock, RefreshCw, Unlock } from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import type {
  HotkeyBinding,
  TargetWindowConfig,
  TelemetrySnapshot,
  WindowEntry,
} from "../types/cadence";
import { MonoTooltip } from "./ui/MonoTooltip";

interface StatusFooterProps {
  telemetry: TelemetrySnapshot;
  targetWindow: TargetWindowConfig;
  windows: WindowEntry[];
  panicHotkey: HotkeyBinding | null;
  version: string;
  onRefreshWindows: () => void;
  onSelectTargetWindow: (win: WindowEntry | null) => void;
  onCapturePanicHotkey: () => void;
  strings: I18nStrings;
}

export function StatusFooter({
  telemetry,
  targetWindow,
  windows,
  panicHotkey,
  version,
  onRefreshWindows,
  onSelectTargetWindow,
  onCapturePanicHotkey,
  strings,
}: StatusFooterProps) {
  const [pickerOpen, setPickerOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!pickerOpen) return;
    function onOutside(e: MouseEvent) {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setPickerOpen(false);
      }
    }
    document.addEventListener("mousedown", onOutside);
    return () => document.removeEventListener("mousedown", onOutside);
  }, [pickerOpen]);

  const totalOps = telemetry.mouse_clicks + telemetry.keyboard_presses;
  const hasTarget = targetWindow.enabled && Boolean(telemetry.target_window_label || targetWindow.process_name);
  const targetLabel = hasTarget
    ? telemetry.target_window_label || targetWindow.process_name || targetWindow.title_contains
    : strings.allWindows;
  const guardPaused = telemetry.guard !== "clear";

  const mouseDot = telemetry.mouse_running ? (guardPaused ? "paused" : "active") : "idle";
  const kbdDot = telemetry.keyboard_running ? (guardPaused ? "paused" : "active") : "idle";
  const macroDot = telemetry.macro_recording
    ? "paused"
    : telemetry.macro_running
    ? guardPaused
      ? "paused"
      : "active"
    : "idle";

  return (
    <footer className="status-footer">
      <div className="status-group">
        <span className="status-chip">
          <span className="beacon" data-state={mouseDot} data-running={telemetry.mouse_running} />
          <span>
            {strings.tabMouse}: {telemetry.mouse_running ? strings.active : strings.idle}
          </span>
        </span>
        <span className="status-chip">
          <span className="beacon" data-state={kbdDot} data-running={telemetry.keyboard_running} />
          <span>
            {strings.tabKeyboard}: {telemetry.keyboard_running ? strings.active : strings.idle}
          </span>
        </span>
        <span className="status-chip">
          <span className="beacon" data-state={macroDot} data-running={telemetry.macro_running} />
          <span>
            {strings.tabMacro}: {telemetry.macro_recording ? strings.record : telemetry.macro_running ? strings.active : strings.idle}
          </span>
        </span>
      </div>

      <div className="status-group">
        <div className="footer-picker-wrap" ref={wrapRef}>
          <MonoTooltip text={strings.tipTargetFooter}>
            <button
              type="button"
              className="footer-btn"
              aria-label="Target window picker"
              aria-expanded={pickerOpen}
              onClick={() => {
                const next = !pickerOpen;
                setPickerOpen(next);
                if (next) onRefreshWindows();
              }}
            >
              {hasTarget ? (
                <Lock size={11} strokeWidth={1.75} />
              ) : (
                <Unlock size={11} strokeWidth={1.75} />
              )}
              <span>{targetLabel}</span>
            </button>
          </MonoTooltip>

          {pickerOpen && (
            <div className="footer-popover" role="listbox" aria-label={strings.targetWindow}>
              <div className="profile-popover-header">
                <span>{strings.targetWindow}</span>
                <button
                  type="button"
                  className="icon-btn"
                  style={{ width: 22, height: 22 }}
                  aria-label={strings.refresh}
                  onClick={onRefreshWindows}
                >
                  <RefreshCw size={11} strokeWidth={1.75} />
                </button>
              </div>
              <div className="footer-popover-list">
                <button
                  type="button"
                  role="option"
                  aria-selected={!targetWindow.enabled}
                  className="mono-select-option"
                  data-selected={!targetWindow.enabled}
                  onClick={() => {
                    onSelectTargetWindow(null);
                    setPickerOpen(false);
                  }}
                >
                  <span>{strings.allWindows}</span>
                  {!targetWindow.enabled && <Check size={11} strokeWidth={2} />}
                </button>
                {windows.map((w) => {
                  const selected = targetWindow.enabled && targetWindow.hwnd === w.hwnd;
                  return (
                    <button
                      key={w.hwnd}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      className="mono-select-option"
                      data-selected={selected}
                      onClick={() => {
                        onSelectTargetWindow(w);
                        setPickerOpen(false);
                      }}
                    >
                      <span className="mono-select-opt-text">
                        <span>{w.title}</span>
                        {w.process_name && <span className="mono-select-opt-sub">{w.process_name}</span>}
                      </span>
                      {selected && <Check size={11} strokeWidth={2} />}
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>

        <span className="tabular">
          {totalOps.toLocaleString()} {strings.ops}
        </span>

        <MonoTooltip text={strings.tipPanicFooter}>
          <button
            type="button"
            className="footer-btn"
            aria-label={strings.panicStop}
            onClick={onCapturePanicHotkey}
          >
            <span>{strings.panicStop}:</span>
            <span className="keycap-pill" style={{ height: 18, padding: "0 5px", fontSize: 9.5 }}>
              {panicHotkey?.label ?? "--"}
            </span>
          </button>
        </MonoTooltip>

        <span className="tabular">v{version}</span>
      </div>
    </footer>
  );
}
