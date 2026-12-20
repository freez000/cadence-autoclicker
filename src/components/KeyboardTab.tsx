import { Keyboard as KeyboardIcon, Play, Square } from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import type {
  AnimPreset,
  KeyboardConfig,
  KeyPressMode,
  RateMode,
  StopCondition,
  TelemetrySnapshot,
  TriggerMode,
} from "../types/cadence";
import { Keyboard3DStage } from "./Keyboard3DStage";

interface KeyboardTabProps {
  config: KeyboardConfig;
  telemetry: TelemetrySnapshot;
  animPreset: AnimPreset;
  animIntensity: number;
  animSpeed: number;
  pressedVk: number | null;
  onChange: (next: KeyboardConfig) => void;
  onChangePreset: (preset: AnimPreset) => void;
  onTestKey: (vk: number, label: string) => void;
  onToggleRun: () => void;
  onStartCaptureTargetKey: () => void;
  onStartCaptureHotkey: () => void;
  strings: I18nStrings;
}

export function KeyboardTab({
  config,
  telemetry,
  animPreset,
  animIntensity,
  animSpeed,
  pressedVk,
  onChange,
  onChangePreset,
  onTestKey,
  onToggleRun,
  onStartCaptureTargetKey,
  onStartCaptureHotkey,
  strings,
}: KeyboardTabProps) {
  const effectiveInterval =
    config.rate_mode === "cps"
      ? Math.max(1, Math.round(1000 / Math.max(0.1, config.kps)))
      : Math.max(1, config.interval_ms);
  const effectiveKps = Math.min(250, 1000 / effectiveInterval);

  return (
    <div className="kbd-split">
      <section className="kbd-stage-well">
        <div className="stage-header">
          <div className="row-inline">
            <span className="section-title">{strings.tabKeyboard}</span>
            <span className="section-hint">{strings.kbdHint}</span>
          </div>
          <div className="row-inline">
            <span className="keycap-pill">{config.target_label}</span>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => onTestKey(config.target_vk, config.target_label)}
            >
              {strings.test}
            </button>
            <select
              className="select"
              style={{ height: 25, fontSize: 11 }}
              aria-label={strings.animPreset}
              value={animPreset}
              onChange={(e) => onChangePreset(e.target.value as AnimPreset)}
            >
              <option value="mechanical">Mechanical</option>
              <option value="pulse">Pulse</option>
              <option value="flat">Flat</option>
              <option value="off">Off</option>
            </select>
          </div>
        </div>

        <Keyboard3DStage
          selectedVk={config.target_vk}
          pressedVk={pressedVk}
          animPreset={animPreset}
          animIntensity={animIntensity}
          animSpeed={animSpeed}
          onSelectKey={(vk, label) => {
            onChange({ ...config, target_vk: vk, target_label: label });
            onTestKey(vk, label);
          }}
        />
      </section>

      <section className="kbd-deck-grid">
        <div className="kbd-deck-col">
          <h2 className="section-title">{strings.targetKey}</h2>
          <div className="row">
            <span className="row-inline">
              <KeyboardIcon size={14} strokeWidth={1.75} />
              <span className="keycap-pill">{config.target_label}</span>
            </span>
            <button type="button" className="btn btn-sm" onClick={onStartCaptureTargetKey}>
              {strings.change}
            </button>
          </div>

          <div className="row">
            <span className="section-hint">{strings.pressMode}</span>
            <div className="segmented">
              {(["tap", "hold"] as KeyPressMode[]).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  className="seg-btn"
                  data-active={config.press_mode === mode}
                  onClick={() => onChange({ ...config, press_mode: mode })}
                >
                  {mode === "tap" ? strings.tap : strings.holdAction}
                </button>
              ))}
            </div>
          </div>

          <div className="row">
            <span className="section-hint">{strings.dwell}</span>
            <div className="row-inline">
              <input
                type="number"
                className="input input-num"
                style={{ width: 64 }}
                min={1}
                max={5000}
                value={config.dwell_ms}
                onChange={(e) => onChange({ ...config, dwell_ms: Math.max(1, Number(e.target.value) || 1) })}
              />
              <span className="telemetry-sub">MS</span>
            </div>
          </div>
        </div>

        <div className="kbd-deck-col">
          <div className="row">
            <h2 className="section-title">{strings.clickCadence}</h2>
            <div className="segmented">
              {(["interval_ms", "cps"] as RateMode[]).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  className="seg-btn"
                  data-active={config.rate_mode === mode}
                  onClick={() => onChange({ ...config, rate_mode: mode })}
                >
                  {mode === "cps" ? strings.kps : strings.interval}
                </button>
              ))}
            </div>
          </div>

          <div className="row" style={{ gap: 8 }}>
            <input
              type="range"
              className="range"
              min={config.rate_mode === "cps" ? 1 : 5}
              max={config.rate_mode === "cps" ? 60 : 1000}
              value={config.rate_mode === "cps" ? Math.round(config.kps) : config.interval_ms}
              onChange={(e) => {
                const v = Number(e.target.value);
                if (config.rate_mode === "cps") {
                  onChange({ ...config, kps: v, interval_ms: Math.max(1, Math.round(1000 / v)) });
                } else {
                  onChange({ ...config, interval_ms: v, kps: Number((1000 / v).toFixed(1)) });
                }
              }}
            />
            <span className="telemetry-sub" style={{ minWidth: 52, textAlign: "right" }}>
              {config.rate_mode === "cps" ? `${config.kps} KPS` : `${config.interval_ms} MS`}
            </span>
          </div>

          <div className="row">
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={config.jitter_enabled}
                onChange={(e) => onChange({ ...config, jitter_enabled: e.target.checked })}
              />
              <span>Jitter</span>
            </label>
            <div className="row-inline">
              <span className="telemetry-sub">+/-</span>
              <input
                type="number"
                className="input input-num"
                style={{ width: 58 }}
                min={0}
                max={2000}
                disabled={!config.jitter_enabled}
                value={config.jitter_ms}
                onChange={(e) => onChange({ ...config, jitter_ms: Math.max(0, Number(e.target.value) || 0) })}
              />
              <span className="telemetry-sub">MS</span>
            </div>
          </div>

          <div className="row">
            <span className="section-hint">{strings.stopCondition}</span>
            <select
              className="select"
              style={{ height: 26, fontSize: 11 }}
              value={config.stop_condition.kind}
              onChange={(e) => {
                const kind = e.target.value as StopCondition["kind"];
                const next: StopCondition =
                  kind === "unlimited"
                    ? { kind: "unlimited" }
                    : kind === "click_count"
                    ? { kind: "click_count", value: 100 }
                    : { kind: "duration_secs", value: 30 };
                onChange({ ...config, stop_condition: next });
              }}
            >
              <option value="unlimited">{strings.unlimited}</option>
              <option value="click_count">{strings.clickCount}</option>
              <option value="duration_secs">{strings.durationSecs}</option>
            </select>
          </div>
          {config.stop_condition.kind !== "unlimited" && (
            <div className="row">
              <span className="section-hint">
                {config.stop_condition.kind === "click_count"
                  ? strings.clickCount
                  : strings.durationSecs}
              </span>
              <input
                type="number"
                className="input input-num"
                style={{ width: 72 }}
                min={1}
                value={config.stop_condition.value}
                onChange={(e) => {
                  if (config.stop_condition.kind === "unlimited") return;
                  onChange({
                    ...config,
                    stop_condition: {
                      kind: config.stop_condition.kind,
                      value: Math.max(1, Number(e.target.value) || 1),
                    },
                  });
                }}
              />
            </div>
          )}
        </div>

        <div className="kbd-deck-col" style={{ justifyContent: "space-between" }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div className="row" style={{ alignItems: "baseline" }}>
              <div>
                <div className="telemetry-big">{effectiveKps.toFixed(1)} KPS</div>
                <div className="telemetry-sub">{effectiveInterval} ms</div>
              </div>
              <div className="telemetry-sub">{telemetry.keyboard_presses.toLocaleString()}</div>
            </div>

            <div className="row">
              <span className="section-hint">{strings.triggerMode}</span>
              <div className="segmented">
                {(["toggle", "hold"] as TriggerMode[]).map((mode) => (
                  <button
                    key={mode}
                    type="button"
                    className="seg-btn"
                    data-active={config.trigger_mode === mode}
                    onClick={() => onChange({ ...config, trigger_mode: mode })}
                  >
                    {mode === "toggle" ? "Toggle" : "Hold"}
                  </button>
                ))}
              </div>
            </div>

            <div className="row">
              <span className="section-hint">{strings.hotkey}</span>
              <button type="button" className="keycap-pill" onClick={onStartCaptureHotkey}>
                {config.hotkey?.label ?? "--"}
              </button>
            </div>
          </div>

          <button
            type="button"
            className="btn btn-primary"
            data-active={telemetry.keyboard_running}
            onClick={onToggleRun}
          >
            <span className="row-inline">
              {telemetry.keyboard_running ? (
                <Square size={14} strokeWidth={2} />
              ) : (
                <Play size={14} strokeWidth={2} />
              )}
              <span>
                {telemetry.keyboard_running ? strings.stopKeys : strings.startKeys}
              </span>
            </span>
            <span className="keycap-pill">{config.hotkey?.label ?? "--"}</span>
          </button>
        </div>
      </section>
    </div>
  );
}
