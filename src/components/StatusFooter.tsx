import { Lock, Unlock } from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import type { HotkeyBinding, TelemetrySnapshot } from "../types/cadence";

interface StatusFooterProps {
  telemetry: TelemetrySnapshot;
  panicHotkey: HotkeyBinding | null;
  version: string;
  strings: I18nStrings;
}

export function StatusFooter({
  telemetry,
  panicHotkey,
  version,
  strings,
}: StatusFooterProps) {
  const totalOps = telemetry.mouse_clicks + telemetry.keyboard_presses;
  const hasTarget = telemetry.target_window_label.trim().length > 0;

  return (
    <footer className="status-footer">
      <div className="status-group">
        <span className="status-chip">
          <span className="beacon" data-running={telemetry.mouse_running} />
          <span>
            {strings.tabMouse}: {telemetry.mouse_running ? strings.active : strings.idle}
          </span>
        </span>
        <span className="status-chip">
          <span className="beacon" data-running={telemetry.keyboard_running} />
          <span>
            {strings.tabKeyboard}: {telemetry.keyboard_running ? strings.active : strings.idle}
          </span>
        </span>
        <span className="status-chip">
          <span className="beacon" data-running={telemetry.macro_running} />
          <span>
            {strings.tabMacro}: {telemetry.macro_running ? strings.active : strings.idle}
          </span>
        </span>
      </div>

      <div className="status-group">
        <span className="status-chip">
          {hasTarget ? (
            <Lock size={12} strokeWidth={1.75} />
          ) : (
            <Unlock size={12} strokeWidth={1.75} />
          )}
          <span>{hasTarget ? telemetry.target_window_label : strings.allWindows}</span>
        </span>
        <span className="tabular">
          {totalOps.toLocaleString()} {strings.ops}
        </span>
        {panicHotkey && (
          <span className="status-chip">
            <span>{strings.panicStop}:</span>
            <span className="keycap-pill" style={{ height: 18, padding: "0 5px", fontSize: 9.5 }}>
              {panicHotkey.label}
            </span>
          </span>
        )}
        <span className="tabular">v{version}</span>
      </div>
    </footer>
  );
}
