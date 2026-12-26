import { useCallback, useRef } from "react";
import { Crosshair, Eye, EyeOff, Play, Square } from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import type {
  AnimPreset,
  ClickKind,
  FixedClickMode,
  MouseButtonKind,
  MouseConfig,
  RateMode,
  StopCondition,
  TelemetrySnapshot,
  TriggerMode,
} from "../types/cadence";
import { Mouse3DStage } from "./Mouse3DStage";
import { MonoSelect } from "./ui/MonoSelect";
import { MonoSlider } from "./ui/MonoSlider";
import { MonoStepper } from "./ui/MonoStepper";
import { MonoTooltip } from "./ui/MonoTooltip";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface AutoClickerTabProps {
  config: MouseConfig;
  telemetry: TelemetrySnapshot;
  show3dMouse: boolean;
  animPreset: AnimPreset;
  animIntensity: number;
  animSpeed: number;
  pressedButton?: MouseButtonKind | null;
  pressedButtons?: readonly MouseButtonKind[];
  onChange: (next: MouseConfig) => void;
  onChangeDebounced?: (next: MouseConfig) => void;
  onToggle3dMouse: () => void;
  onChangePreset: (preset: AnimPreset) => void;
  onTestButton: (button: MouseButtonKind) => void;
  onToggleRun: () => void;
  onStartCaptureHotkey: () => void;
  onStartPickPoint: () => void;
  strings: I18nStrings;
}

export function AutoClickerTab({
  config,
  telemetry,
  show3dMouse,
  animPreset,
  animIntensity,
  animSpeed,
  pressedButton,
  pressedButtons,
  onChange,
  onChangeDebounced,
  onToggle3dMouse,
  onChangePreset,
  onTestButton,
  onToggleRun,
  onStartCaptureHotkey,
  onStartPickPoint,
  strings,
}: AutoClickerTabProps) {
  const configRef = useRef(config);
  const onChangeRef = useRef(onChange);
  const onTestButtonRef = useRef(onTestButton);
  configRef.current = config;
  onChangeRef.current = onChange;
  onTestButtonRef.current = onTestButton;

  const handleSelectAndTest = useCallback((btn: MouseButtonKind) => {
    onChangeRef.current({ ...configRef.current, button: btn });
    onTestButtonRef.current(btn);
  }, []);

  const effectiveInterval =
    config.rate_mode === "cps"
      ? Math.max(1, Math.round(1000 / Math.max(0.1, config.cps)))
      : Math.max(1, config.interval_ms);
  const effectiveCps = Math.min(250, 1000 / effectiveInterval);

  const buttons: Array<{ id: MouseButtonKind; label: string }> = [
    { id: "left", label: strings.left },
    { id: "middle", label: strings.middle },
    { id: "right", label: strings.right },
  ];

  const clickTypes: Array<{ id: ClickKind; label: string }> = [
    { id: "single", label: strings.single },
    { id: "double", label: strings.double },
    { id: "hold", label: strings.holdAction },
  ];

  const triggerModes: Array<{ id: TriggerMode; label: string }> = [
    { id: "toggle", label: strings.toggleMode },
    { id: "hold", label: strings.holdMode },
  ];

  const presetOptions = [
    { value: "mechanical" as AnimPreset, label: "Mechanical" },
    { value: "pulse" as AnimPreset, label: "Pulse" },
    { value: "flat" as AnimPreset, label: "Flat" },
    { value: "off" as AnimPreset, label: "Off" },
  ];

  const startStopBtn = (
    <button
      type="button"
      className="btn btn-primary"
      data-active={telemetry.mouse_running}
      onClick={onToggleRun}
    >
      <span className="row-inline">
        {telemetry.mouse_running ? (
          <Square size={14} strokeWidth={2} />
        ) : (
          <Play size={14} strokeWidth={2} />
        )}
        <span>{telemetry.mouse_running ? strings.stopClicking : strings.startClicking}</span>
      </span>
      <span className="keycap-pill">{config.hotkey?.label ?? "--"}</span>
    </button>
  );

  const parameterDeck = (
    <section className="deck-col">
      <div className="section-block">
        <div className="row">
          <h2 className="section-title">{strings.clickCadence}</h2>
          <div className="row-inline">
            {!show3dMouse && (
              <MonoTooltip text={strings.show3dMouse}>
                <button
                  type="button"
                  className="btn btn-sm btn-ghost"
                  aria-label={strings.show3dMouse}
                  onClick={onToggle3dMouse}
                >
                  <Eye size={12} strokeWidth={1.75} />
                  <span>3D</span>
                </button>
              </MonoTooltip>
            )}
            <div className="segmented">
              {(["interval_ms", "cps"] as RateMode[]).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  className="seg-btn"
                  data-active={config.rate_mode === mode}
                  onClick={() => onChange({ ...config, rate_mode: mode })}
                >
                  {mode === "cps" ? strings.cps : strings.interval}
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="row" style={{ gap: 14 }}>
          <MonoSlider
            ariaLabel={strings.clickCadence}
            min={config.rate_mode === "cps" ? 1 : 5}
            max={config.rate_mode === "cps" ? 100 : 1000}
            value={config.rate_mode === "cps" ? Math.round(config.cps) : config.interval_ms}
            onChange={(v) => {
              const emitChange = onChangeDebounced ?? onChange;
              if (config.rate_mode === "cps") {
                emitChange({ ...config, cps: v, interval_ms: Math.max(1, Math.round(1000 / v)) });
              } else {
                emitChange({ ...config, interval_ms: v, cps: Number((1000 / v).toFixed(1)) });
              }
            }}
          />
          <MonoStepper
            ariaLabel={config.rate_mode === "cps" ? "CPS value" : "Interval ms"}
            min={1}
            max={config.rate_mode === "cps" ? 250 : 60000}
            unit={config.rate_mode === "cps" ? "CPS" : "MS"}
            width={118}
            value={config.rate_mode === "cps" ? config.cps : config.interval_ms}
            onChange={(v) => {
              if (config.rate_mode === "cps") {
                onChange({
                  ...config,
                  cps: Math.min(250, v),
                  interval_ms: Math.max(1, Math.round(1000 / v)),
                });
              } else {
                onChange({ ...config, interval_ms: v, cps: Number((1000 / v).toFixed(1)) });
              }
            }}
          />
        </div>

        <div className="row">
          <ToggleSwitch
            checked={config.jitter_enabled}
            onChange={(jitter_enabled) => onChange({ ...config, jitter_enabled })}
            label={strings.humanize}
          />
          <MonoStepper
            ariaLabel="Jitter ms"
            min={0}
            max={2000}
            unit="MS"
            width={108}
            disabled={!config.jitter_enabled}
            value={config.jitter_ms}
            onChange={(jitter_ms) => onChange({ ...config, jitter_ms })}
          />
        </div>
      </div>

      <div className="section-block">
        <h2 className="section-title">{strings.buttonAndAction}</h2>
        <div className="row">
          <span className="section-hint">{strings.targetButton}</span>
          <div className="segmented">
            {buttons.map((b) => (
              <button
                key={b.id}
                type="button"
                className="seg-btn"
                data-active={config.button === b.id}
                onClick={() => {
                  onChange({ ...config, button: b.id });
                  onTestButton(b.id);
                }}
              >
                {b.label}
              </button>
            ))}
          </div>
        </div>

        <div className="row">
          <span className="section-hint">{strings.clickType}</span>
          <div className="segmented">
            {clickTypes.map((c) => (
              <button
                key={c.id}
                type="button"
                className="seg-btn"
                data-active={config.click_kind === c.id}
                onClick={() => onChange({ ...config, click_kind: c.id })}
              >
                {c.label}
              </button>
            ))}
          </div>
        </div>

        <div className="row">
          <span className="section-hint">{strings.triggerMode}</span>
          <div className="segmented">
            {triggerModes.map((m) => (
              <button
                key={m.id}
                type="button"
                className="seg-btn"
                data-active={config.trigger_mode === m.id}
                onClick={() => onChange({ ...config, trigger_mode: m.id })}
              >
                {m.label}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="section-block">
        <div className="row">
          <h2 className="section-title">{strings.cursorPosition}</h2>
          <div className="segmented">
            <button
              type="button"
              className="seg-btn"
              data-active={config.position_mode.mode === "follow_cursor"}
              onClick={() => onChange({ ...config, position_mode: { mode: "follow_cursor" } })}
            >
              {strings.followCursor}
            </button>
            <button
              type="button"
              className="seg-btn"
              data-active={config.position_mode.mode === "fixed"}
              onClick={() =>
                onChange({
                  ...config,
                  position_mode:
                    config.position_mode.mode === "fixed"
                      ? config.position_mode
                      : { mode: "fixed", x: 960, y: 540 },
                })
              }
            >
              {strings.fixedPoint}
            </button>
          </div>
        </div>

        {config.position_mode.mode === "fixed" && (
          <>
            <div className="row">
              <div className="row-inline">
                <MonoStepper
                  ariaLabel="Fixed X"
                  unit="X"
                  min={-10000}
                  max={20000}
                  step={10}
                  width={126}
                  value={config.position_mode.x}
                  onChange={(x) => {
                    if (config.position_mode.mode !== "fixed") return;
                    onChange({
                      ...config,
                      position_mode: { mode: "fixed", x, y: config.position_mode.y },
                    });
                  }}
                />
                <MonoStepper
                  ariaLabel="Fixed Y"
                  unit="Y"
                  min={-10000}
                  max={20000}
                  step={10}
                  width={126}
                  value={config.position_mode.y}
                  onChange={(y) => {
                    if (config.position_mode.mode !== "fixed") return;
                    onChange({
                      ...config,
                      position_mode: { mode: "fixed", x: config.position_mode.x, y },
                    });
                  }}
                />
              </div>
              <MonoTooltip text={strings.tipPick}>
                <button type="button" className="btn btn-sm" onClick={onStartPickPoint}>
                  <Crosshair size={13} strokeWidth={1.75} />
                  <span>{strings.pickPoint}</span>
                </button>
              </MonoTooltip>
            </div>
            <div className="row">
              <ToggleSwitch
                checked={config.show_fixed_reticle}
                onChange={(show_fixed_reticle) => onChange({ ...config, show_fixed_reticle })}
                label={strings.showFixedReticle}
              />
            </div>
            <div className="row">
              <span className="section-hint">{strings.clickDelivery}</span>
              <div className="segmented">
                {(
                  [
                    {
                      id: "background" as FixedClickMode,
                      label: strings.deliveryBackground,
                      tip: strings.tipDeliveryBackground,
                    },
                    {
                      id: "snap_return" as FixedClickMode,
                      label: strings.deliverySnapReturn,
                      tip: strings.tipDeliverySnapReturn,
                    },
                    {
                      id: "standard" as FixedClickMode,
                      label: strings.deliveryStandard,
                      tip: strings.tipDeliveryStandard,
                    },
                  ] as const
                ).map((mode) => (
                  <MonoTooltip key={mode.id} text={mode.tip}>
                    <button
                      type="button"
                      className="seg-btn"
                      data-active={config.fixed_click_mode === mode.id}
                      onClick={() => onChange({ ...config, fixed_click_mode: mode.id })}
                    >
                      {mode.label}
                    </button>
                  </MonoTooltip>
                ))}
              </div>
            </div>
          </>
        )}
      </div>

      <div className="section-block">
        <div className="row">
          <h2 className="section-title">{strings.stopCondition}</h2>
          <div className="segmented">
            {(["unlimited", "click_count", "duration_secs"] as StopCondition["kind"][]).map(
              (kind) => (
                <button
                  key={kind}
                  type="button"
                  className="seg-btn"
                  data-active={config.stop_condition.kind === kind}
                  onClick={() => {
                    const next: StopCondition =
                      kind === "unlimited"
                        ? { kind: "unlimited" }
                        : kind === "click_count"
                        ? { kind: "click_count", value: 100 }
                        : { kind: "duration_secs", value: 30 };
                    onChange({ ...config, stop_condition: next });
                  }}
                >
                  {kind === "unlimited"
                    ? strings.unlimited
                    : kind === "click_count"
                    ? strings.clickCount
                    : strings.durationSecs}
                </button>
              )
            )}
          </div>
        </div>

        {config.stop_condition.kind !== "unlimited" && (
          <div className="row">
            <span className="section-hint">
              {config.stop_condition.kind === "click_count"
                ? strings.clickCount
                : strings.durationSecs}
            </span>
            <MonoStepper
              ariaLabel="Limit value"
              min={1}
              max={1000000}
              width={118}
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

      <div className="section-block">
        <div className="row">
          <h2 className="section-title">{strings.hotkey}</h2>
          <button type="button" className="keycap-pill" onClick={onStartCaptureHotkey}>
            {config.hotkey?.label ?? "--"}
          </button>
        </div>
      </div>
    </section>
  );

  if (!show3dMouse) {
    return (
      <div className="mouse-deck-wrap">
        <div className="mouse-compact-header">
          <div className="row-inline" style={{ gap: 22 }}>
            <div>
              <div className="telemetry-big">{effectiveCps.toFixed(1)} CPS</div>
              <div className="telemetry-sub">{effectiveInterval} ms</div>
            </div>
            <div>
              <div className="telemetry-big">{telemetry.mouse_clicks.toLocaleString()}</div>
              <div className="telemetry-sub">{strings.ops}</div>
            </div>
          </div>
          <div style={{ width: 260 }}>{startStopBtn}</div>
        </div>
        {parameterDeck}
      </div>
    );
  }

  return (
    <div className="mouse-split">
      <section className="mouse-stage-col">
        <div>
          <div className="stage-header">
            <span className="section-title">{strings.mouseStageTitle}</span>
            <div className="row-inline">
              <MonoSelect
                compact
                align="right"
                ariaLabel={strings.animPreset}
                value={animPreset}
                options={presetOptions}
                onChange={onChangePreset}
              />
              <MonoTooltip text={strings.hide3dMouse} placement="bottom">
                <button
                  type="button"
                  className="icon-btn"
                  style={{ width: 25, height: 25 }}
                  aria-label={strings.hide3dMouse}
                  onClick={onToggle3dMouse}
                >
                  <EyeOff size={13} strokeWidth={1.75} />
                </button>
              </MonoTooltip>
            </div>
          </div>

          <Mouse3DStage
            selectedButton={config.button}
            pressedButton={pressedButton}
            pressedButtons={pressedButtons}
            isRunning={telemetry.mouse_running}
            animPreset={animPreset}
            animIntensity={animIntensity}
            animSpeed={animSpeed}
            onSelectAndTest={handleSelectAndTest}
          />
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div
            style={{
              borderTop: "1px solid var(--border-subtle)",
              paddingTop: 10,
              display: "flex",
              justifyContent: "space-between",
              alignItems: "baseline",
            }}
          >
            <div>
              <div className="telemetry-big">{effectiveCps.toFixed(1)} CPS</div>
              <div className="telemetry-sub">{effectiveInterval} ms</div>
            </div>
            <div className="telemetry-sub" style={{ textAlign: "right" }}>
              <div>{telemetry.mouse_clicks.toLocaleString()}</div>
              <div>{strings.ops}</div>
            </div>
          </div>
          {startStopBtn}
        </div>
      </section>

      {parameterDeck}
    </div>
  );
}
