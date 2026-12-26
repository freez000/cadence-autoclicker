import { useEffect, useState } from "react";
import {
  GripVertical,
  Keyboard,
  Layers,
  Lock,
  Mouse,
  ShieldAlert,
  Unlock,
} from "lucide-react";

import {
  bridge,
  createDefaultStore,
  createDefaultTelemetry,
} from "../lib/tauriBridge";
import type { AppConfigStore, TelemetrySnapshot } from "../types/cadence";

export function HudOverlay() {
  const [store, setStore] = useState<AppConfigStore>(createDefaultStore);
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot>(createDefaultTelemetry);

  useEffect(() => {
    document.documentElement.classList.add("hud-window");
    let cancelled = false;
    let unsubs: Array<() => void> = [];

    void (async () => {
      const state = await bridge.getState();
      if (cancelled) return;
      setStore(state.store);
      setTelemetry(state.telemetry);

      const registered = await Promise.all([
        bridge.onTelemetry((snap) => {
          if (!cancelled) setTelemetry(snap);
        }),
        bridge.onStoreUpdated((next) => {
          if (!cancelled) setStore(next);
        }),
      ]);
      if (cancelled) {
        registered.forEach((fn) => fn());
      } else {
        unsubs = registered;
      }
    })();

    return () => {
      cancelled = true;
      document.documentElement.classList.remove("hud-window");
      unsubs.forEach((fn) => fn());
    };
  }, []);

  const anyRunning =
    telemetry.mouse_running || telemetry.keyboard_running || telemetry.macro_running;
  const isGuard = telemetry.guard !== "clear";
  const rateText = telemetry.mouse_running
    ? `${telemetry.effective_mouse_cps.toFixed(1)} CPS`
    : telemetry.keyboard_running
    ? `${telemetry.effective_keyboard_kps.toFixed(1)} KPS`
    : "0.0 CPS";
  const totalOps = telemetry.mouse_clicks + telemetry.keyboard_presses;
  const activeProfile =
    store.profiles.find((p) => p.id === store.active_profile_id) ?? store.profiles[0];

  return (
    <div
      className="hud-card"
      data-active={anyRunning}
      data-guard={isGuard}
      onMouseUp={() => {
        if (!store.ui.hud.click_through) {
          void bridge.persistCurrentHudPosition();
        }
      }}
    >
      <div className="hud-header">
        <span className="hud-drag" data-tauri-drag-region>
          <GripVertical size={11} strokeWidth={1.75} />
          <span data-tauri-drag-region>{telemetry.active_profile_name || activeProfile.name}</span>
        </span>
        <span
          className="hud-badge"
          data-state={isGuard ? "guard" : anyRunning ? "active" : "idle"}
        >
          <span
            className="beacon"
            data-state={isGuard ? "paused" : anyRunning ? "active" : "idle"}
          />
          {isGuard ? (
            <>
              <ShieldAlert size={9} strokeWidth={2} />
              <span>GUARD</span>
            </>
          ) : anyRunning ? (
            "ACTIVE"
          ) : (
            "IDLE"
          )}
        </span>
      </div>

      <div className="hud-mid">
        <div className="hud-modules">
          <Mouse
            size={14}
            strokeWidth={1.75}
            className="hud-mod-icon"
            data-running={telemetry.mouse_running}
          />
          <Keyboard
            size={14}
            strokeWidth={1.75}
            className="hud-mod-icon"
            data-running={telemetry.keyboard_running}
          />
          <Layers
            size={14}
            strokeWidth={1.75}
            className="hud-mod-icon"
            data-running={telemetry.macro_running}
          />
        </div>

        <div className="hud-stats">
          {store.ui.hud.show_rate && <div className="hud-rate">{rateText}</div>}
          {store.ui.hud.show_count && (
            <div className="hud-count">{totalOps.toLocaleString()} ops</div>
          )}
        </div>
      </div>

      <div className="hud-footer">
        {store.ui.hud.show_target ? (
          <span className="hud-target">
            {telemetry.target_window_label ? (
              <Lock size={9} strokeWidth={1.75} />
            ) : (
              <Unlock size={9} strokeWidth={1.75} />
            )}
            <span>{telemetry.target_window_label || "All windows"}</span>
          </span>
        ) : (
          <span />
        )}
        <span>{activeProfile.mouse.hotkey?.label ?? "--"}</span>
      </div>
    </div>
  );
}
