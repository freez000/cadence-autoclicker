import { ShieldAlert } from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import type { GuardStatus } from "../types/cadence";

interface GuiGuardBannerProps {
  guard: GuardStatus;
  warning?: string | null;
  strings: I18nStrings;
}

export function GuiGuardBanner({ guard, warning, strings }: GuiGuardBannerProps) {
  if (guard === "clear" && !warning) return null;

  const messageMap: Record<Exclude<GuardStatus, "clear">, string> = {
    own_app_focused: strings.guardOwnFocus,
    cursor_over_gui: strings.guardCursorGui,
    fixed_point_over_gui: strings.guardFixedGui,
    target_window_lost: strings.guardTargetLost,
    target_window_minimized: strings.guardTargetMin,
    blocked_uipi: strings.guardUipi,
  };

  const text = guard !== "clear" ? messageMap[guard] : warning;

  return (
    <div className="guard-banner" role="status" aria-live="polite">
      <span className="guard-hatch" aria-hidden="true" />
      <ShieldAlert size={14} strokeWidth={1.75} />
      <span>{text}</span>
    </div>
  );
}
