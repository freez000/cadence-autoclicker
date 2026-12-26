import { useCallback, useRef } from "react";
import { Eye, EyeOff, Keyboard as KeyboardIcon, Play, Square } from "lucide-react";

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
import { MonoSelect } from "./ui/MonoSelect";
import { MonoSlider } from "./ui/MonoSlider";
import { MonoStepper } from "./ui/MonoStepper";
import { MonoTooltip } from "./ui/MonoTooltip";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface KeyboardTabProps {
  config: KeyboardConfig;
  telemetry: TelemetrySnapshot;
  show3dKeyboard: boolean;
  animPreset: AnimPreset;
  animIntensity: number;
  animSpeed: number;
  pressedVk?: number | null;
  pressedVks?: readonly number[];
  onChange: (next: KeyboardConfig) => void;
  onChangeDebounced?: (next: KeyboardConfig) => void;
  onToggle3dKeyboard: () => void;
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
  show3dKeyboard,
  animPreset,
  animIntensity,
  animSpeed,
  pressedVk,
  pressedVks,
  onChange,
  onChangeDebounced,
  onToggle3dKeyboard,
  onChangePreset,
  onTestKey,
  onToggleRun,
  onStartCaptureTargetKey,
  onStartCaptureHotkey,
  strings,
}: KeyboardTabProps) {
  const configRef = useRef(config);
  const onChangeRef = useRef(onChange);
  const onTestKeyRef = useRef(onTestKey);
  configRef.current = config;
  onChangeRef.current = onChange;
  onTestKeyRef.current = onTestKey;

  const handleSelectKey = useCallback((vk: number, label: string) => {
    onChangeRef.current({ ...configRef.current, target_vk: vk, target_label: label });
    onTestKeyRef.current(vk, label);
  }, []);

  const effectiveInterval =
    config.rate_mode === "cps"
      ? Math.max(1, Math.round(1000 / Math.max(0.1, config.kps)))
      : Math.max(1, config.interval_ms);
  const effectiveKps = Math.min(250, 1000 / effectiveInterval);

  const presetOptions = [
    { value: "mechanical" as AnimPreset, label: "Mechanical" },
    { value: "pulse" as AnimPreset, label: "Pulse" },
    { value: "flat" as AnimPreset, label: "Flat" },
    { value: "off" as AnimPreset, label: "Off" },
  ];

  const stopOptions = [
    { value: "unlimited" as StopCondition["kind"], label: strings.unlimited },
    { value: "click_count" as StopCondition["kind"], label: strings.clickCount },
    { value: "duration_secs" as StopCondition["kind"], label: strings.durationSecs },
  ];

  return (
    <div className="kbd-split">
      {show3dKeyboard ? (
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
              <MonoSelect
                compact
                align="right"
                ariaLabel={strings.animPreset}
                value={animPreset}
                options={presetOptions}
                onChange={onChangePreset}
              />
              <MonoTooltip text={strings.hide3dKeyboard} placement="bottom">
                <button
                  type="button"
                  className="icon-btn"
                  style={{ width: 25, height: 25 }}
                  aria-label={strings.hide3dKeyboard}
                  onClick={onToggle3dKeyboard}
                >
                  <EyeOff size={13} strokeWidth={1.75} />
                </button>
              </MonoTooltip>
            </div>
          </div>

          <Keyboard3DStage
            selectedVk={config.target_vk}
            pressedVk={pressedVk}
            pressedVks={pressedVks}
            animPreset={animPreset}
            animIntensity={animIntensity}
            animSpeed={animSpeed}
            onSelectKey={handleSelectKey}
          />
        </section>
      ) : (
        <div className="mouse-compact-header">
          <div className="row-inline" style={{ gap: 16 }}>
            <span className="section-title">{strings.tabKeyboard}</span>
            <span className="keycap-pill">{config.target_label}</span>
          </div>
          <button type="button" className="btn btn-sm" onClick={onToggle3dKeyboard}>
            <Eye size={12} strokeWidth={1.75} />
            <span>{strings.show3dKeyboard}</span>
          </button>
        </div>
      )}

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
            <MonoStepper
              ariaLabel="Key dwell ms"
              min={1}
              max={5000}
              unit="MS"
              width={106}
              value={config.dwell_ms}
              onChange={(dwell_ms) => onChange({ ...config, dwell_ms })}
            />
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

          <div className="row" style={{ gap: 10 }}>
            <MonoSlider
              ariaLabel={strings.clickCadence}
              min={config.rate_mode === "cps" ? 1 : 5}
              max={config.rate_mode === "cps" ? 60 : 1000}
              value={config.rate_mode === "cps" ? Math.round(config.kps) : config.interval_ms}
              onChange={(v) => {
                const emitChange = onChangeDebounced ?? onChange;
                if (config.rate_mode === "cps") {
                  emitChange({ ...config, kps: v, interval_ms: Math.max(1, Math.round(1000 / v)) });
                } else {
                  emitChange({ ...config, interval_ms: v, kps: Number((1000 / v).toFixed(1)) });
                }
              }}
            />
            <span className="telemetry-sub" style={{ minWidth: 52, textAlign: "right" }}>
              {config.rate_mode === "cps" ? `${config.kps} KPS` : `${config.interval_ms} MS`}
            </span>
          </div>

          <div className="row">
            <ToggleSwitch
              checked={config.jitter_enabled}
              onChange={(jitter_enabled) => onChange({ ...config, jitter_enabled })}
              label="Jitter"
            />
            <MonoStepper
              ariaLabel="Keyboard jitter ms"
              min={0}
              max={2000}
              unit="MS"
              width={98}
              disabled={!config.jitter_enabled}
              value={config.jitter_ms}
              onChange={(jitter_ms) => onChange({ ...config, jitter_ms })}
            />
          </div>

          <div className="row">
            <span className="section-hint">{strings.stopCondition}</span>
            <MonoSelect
              compact
              align="right"
              minWidth={128}
              ariaLabel={strings.stopCondition}
              value={config.stop_condition.kind}
              options={stopOptions}
              onChange={(kind) => {
                const next: StopCondition =
                  kind === "unlimited"
                    ? { kind: "unlimited" }
                    : kind === "click_count"
                    ? { kind: "click_count", value: 100 }
                    : { kind: "duration_secs", value: 30 };
                onChange({ ...config, stop_condition: next });
              }}
            />
          </div>

          {config.stop_condition.kind !== "unlimited" && (
            <div className="row">
              <span className="section-hint">
                {config.stop_condition.kind === "click_count"
                  ? strings.clickCount
                  : strings.durationSecs}
              </span>
              <MonoStepper
                ariaLabel="Keyboard limit value"
                min={1}
                max={1000000}
                width={106}
                value={config.stop_condition.value}
                onChange={(value) => {
                  if (config.stop_condition.kind === "unlimited") return;
                  onChange({
                    ...config,
                    stop_condition: { kind: config.stop_condition.kind, value },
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
              <span>{telemetry.keyboard_running ? strings.stopKeys : strings.startKeys}</span>
            </span>
            <span className="keycap-pill">{config.hotkey?.label ?? "--"}</span>
          </button>
        </div>
      </section>
    </div>
  );
}
