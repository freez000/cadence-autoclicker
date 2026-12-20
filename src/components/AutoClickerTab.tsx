import { Crosshair, Play, Square } from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import type {
  AnimPreset,
  ClickKind,
  MouseButtonKind,
  MouseConfig,
  RateMode,
  StopCondition,
  TelemetrySnapshot,
  TriggerMode,
} from "../types/cadence";
import { Mouse3DStage } from "./Mouse3DStage";

interface AutoClickerTabProps {
  config: MouseConfig;
  telemetry: TelemetrySnapshot;
  animPreset: AnimPreset;
  animIntensity: number;
  animSpeed: number;
  pressedButton: MouseButtonKind | null;
  onChange: (next: MouseConfig) => void;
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
  animPreset,
  animIntensity,
  animSpeed,
  pressedButton,
  onChange,
  onChangePreset,
  onTestButton,
  onToggleRun,
  onStartCaptureHotkey,
  onStartPickPoint,
  strings,
}: AutoClickerTabProps) {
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

  return (
    <div className="mouse-split">
      <section className="mouse-stage-col">
        <div>
          <div className="stage-header">
            <span className="section-title">{strings.mouseStageTitle}</span>
            <div className="row-inline">
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => onTestButton(config.button)}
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

          <Mouse3DStage
            selectedButton={config.button}
            pressedButton={pressedButton}
            isRunning={telemetry.mouse_running}
            animPreset={animPreset}
            animIntensity={animIntensity}
            animSpeed={animSpeed}
            onSelectAndTest={(btn) => {
              onChange({ ...config, button: btn });
              onTestButton(btn);
            }}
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
              <div>clics</div>
            </div>
          </div>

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
              <span>
                {telemetry.mouse_running ? strings.stopClicking : strings.startClicking}
              </span>
            </span>
            <span className="keycap-pill">{config.hotkey?.label ?? "--"}</span>
          </button>
        </div>
      </section>

      <section className="deck-col">
        <div className="section-block">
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
                  {mode === "cps" ? strings.cps : strings.interval}
                </button>
              ))}
            </div>
          </div>

          <div className="row" style={{ gap: 12 }}>
            <input
              type="range"
              className="range"
              min={config.rate_mode === "cps" ? 1 : 5}
              max={config.rate_mode === "cps" ? 100 : 1000}
              value={config.rate_mode === "cps" ? Math.round(config.cps) : config.interval_ms}
              onChange={(e) => {
                const v = Number(e.target.value);
                if (config.rate_mode === "cps") {
                  onChange({ ...config, cps: v, interval_ms: Math.max(1, Math.round(1000 / v)) });
                } else {
                  onChange({ ...config, interval_ms: v, cps: Number((1000 / v).toFixed(1)) });
                }
              }}
            />
            <input
              type="number"
              className="input input-num"
              min={1}
              max={config.rate_mode === "cps" ? 250 : 60000}
              value={config.rate_mode === "cps" ? config.cps : config.interval_ms}
              onChange={(e) => {
                const v = Math.max(1, Number(e.target.value) || 1);
                if (config.rate_mode === "cps") {
                  onChange({ ...config, cps: Math.min(250, v), interval_ms: Math.max(1, Math.round(1000 / v)) });
                } else {
                  onChange({ ...config, interval_ms: v, cps: Number((1000 / v).toFixed(1)) });
                }
              }}
            />
            <span className="telemetry-sub" style={{ minWidth: 28 }}>
              {config.rate_mode === "cps" ? "CPS" : "MS"}
            </span>
          </div>

          <div className="row">
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={config.jitter_enabled}
                onChange={(e) => onChange({ ...config, jitter_enabled: e.target.checked })}
              />
              <span>{strings.humanize}</span>
            </label>
            <div className="row-inline">
              <span className="telemetry-sub">+/-</span>
              <input
                type="number"
                className="input input-num"
                style={{ width: 64 }}
                min={0}
                max={2000}
                disabled={!config.jitter_enabled}
                value={config.jitter_ms}
                onChange={(e) => onChange({ ...config, jitter_ms: Math.max(0, Number(e.target.value) || 0) })}
              />
              <span className="telemetry-sub">MS</span>
            </div>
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
            <div className="row">
              <div className="row-inline">
                <span className="telemetry-sub">X</span>
                <input
                  type="number"
                  className="input input-num"
                  value={config.position_mode.x}
                  onChange={(e) => {
                    if (config.position_mode.mode !== "fixed") return;
                    onChange({
                      ...config,
                      position_mode: {
                        mode: "fixed",
                        x: Number(e.target.value) || 0,
                        y: config.position_mode.y,
                      },
                    });
                  }}
                />
                <span className="telemetry-sub" style={{ marginLeft: 8 }}>Y</span>
                <input
                  type="number"
                  className="input input-num"
                  value={config.position_mode.y}
                  onChange={(e) => {
                    if (config.position_mode.mode !== "fixed") return;
                    onChange({
                      ...config,
                      position_mode: {
                        mode: "fixed",
                        x: config.position_mode.x,
                        y: Number(e.target.value) || 0,
                      },
                    });
                  }}
                />
              </div>
              <button type="button" className="btn btn-sm" onClick={onStartPickPoint}>
                <Crosshair size={13} strokeWidth={1.75} />
                <span>{strings.pickPoint}</span>
              </button>
            </div>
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
              <input
                type="number"
                className="input input-num"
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

        <div className="section-block">
          <div className="row">
            <div>
              <h2 className="section-title">{strings.hotkey}</h2>
              <p className="section-hint">{strings.captureSubtitle}</p>
            </div>
            <button type="button" className="keycap-pill" onClick={onStartCaptureHotkey}>
              {config.hotkey?.label ?? "--"}
            </button>
          </div>
        </div>
      </section>
    </div>
  );
}
