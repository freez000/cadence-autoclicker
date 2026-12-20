import { useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  CircleDot,
  Clock,
  Copy,
  Keyboard as KeyboardIcon,
  MousePointerClick,
  Play,
  Plus,
  Square,
  Trash2,
} from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import type {
  ClickKind,
  MacroProfileConfig,
  MacroRepeatMode,
  MacroScript,
  MacroStep,
  MouseButtonKind,
  TelemetrySnapshot,
} from "../types/cadence";
import { MonoSelect } from "./ui/MonoSelect";
import { MonoStepper } from "./ui/MonoStepper";
import { MonoTooltip } from "./ui/MonoTooltip";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface MacroTabProps {
  config: MacroProfileConfig;
  telemetry: TelemetrySnapshot;
  onChange: (next: MacroProfileConfig) => void;
  onTogglePlay: () => void;
  onToggleRecord: () => void;
  onStartCapturePlayHotkey: () => void;
  onStartCaptureRecordHotkey: () => void;
  onStartCaptureStepKey: (stepId: string) => void;
  strings: I18nStrings;
}

function stepLabel(step: MacroStep): {
  title: string;
  detail: string;
  kind: "mouse" | "key" | "delay";
} {
  switch (step.type) {
    case "mouse_click":
      return {
        title: `Mouse ${step.button} ${step.click_kind}`,
        detail: step.x !== null && step.y !== null ? `${step.x}, ${step.y}` : "Cursor",
        kind: "mouse",
      };
    case "mouse_move":
      return {
        title: "Mouse move",
        detail: `${step.x}, ${step.y}`,
        kind: "mouse",
      };
    case "key_tap":
      return {
        title: "Key tap",
        detail: `${step.label} (${step.dwell_ms}ms)`,
        kind: "key",
      };
    case "key_down":
      return { title: "Key down", detail: step.label, kind: "key" };
    case "key_up":
      return { title: "Key up", detail: step.label, kind: "key" };
    case "delay":
      return { title: "Delay", detail: `${step.ms} ms`, kind: "delay" };
  }
}

let stepSeq = 1;
function makeStepId(): string {
  stepSeq += 1;
  return `step-${Date.now()}-${stepSeq}`;
}

export function MacroTab({
  config,
  telemetry,
  onChange,
  onTogglePlay,
  onToggleRecord,
  onStartCapturePlayHotkey,
  onStartCaptureRecordHotkey,
  onStartCaptureStepKey,
  strings,
}: MacroTabProps) {
  const [selectedStepId, setSelectedStepId] = useState<string | null>(null);

  const activeMacro =
    config.macros.find((m) => m.id === config.active_macro_id) ?? config.macros[0];
  const selectedStep =
    activeMacro.steps.find((s) => s.id === selectedStepId) ?? activeMacro.steps[0] ?? null;

  function updateActiveMacro(updater: (m: MacroScript) => MacroScript) {
    const macros = config.macros.map((m) => (m.id === activeMacro.id ? updater(m) : m));
    onChange({ ...config, macros });
  }

  function createMacro() {
    const idx = config.macros.length + 1;
    const newScript: MacroScript = {
      id: `macro-${Date.now()}`,
      name: `Sequence ${idx}`,
      steps: [],
      repeat_mode: { mode: "once" },
      speed_multiplier: 1.0,
    };
    onChange({
      ...config,
      active_macro_id: newScript.id,
      macros: [...config.macros, newScript],
    });
  }

  function deleteMacro() {
    if (config.macros.length <= 1) return;
    const rest = config.macros.filter((m) => m.id !== activeMacro.id);
    onChange({
      ...config,
      active_macro_id: rest[0].id,
      macros: rest,
    });
  }

  function addStep(step: MacroStep) {
    updateActiveMacro((m) => ({ ...m, steps: [...m.steps, step] }));
    setSelectedStepId(step.id);
  }

  function moveStep(index: number, delta: number) {
    const target = index + delta;
    if (target < 0 || target >= activeMacro.steps.length) return;
    updateActiveMacro((m) => {
      const next = [...m.steps];
      const [item] = next.splice(index, 1);
      next.splice(target, 0, item);
      return { ...m, steps: next };
    });
  }

  function duplicateStep(index: number) {
    const orig = activeMacro.steps[index];
    if (!orig) return;
    const copy: MacroStep = { ...orig, id: makeStepId() };
    updateActiveMacro((m) => {
      const next = [...m.steps];
      next.splice(index + 1, 0, copy);
      return { ...m, steps: next };
    });
    setSelectedStepId(copy.id);
  }

  function deleteStep(id: string) {
    updateActiveMacro((m) => ({ ...m, steps: m.steps.filter((s) => s.id !== id) }));
    if (selectedStepId === id) setSelectedStepId(null);
  }

  function updateStep(next: MacroStep) {
    updateActiveMacro((m) => ({
      ...m,
      steps: m.steps.map((s) => (s.id === next.id ? next : s)),
    }));
  }

  const totalDurationMs = activeMacro.steps.reduce((acc, s) => {
    if (s.type === "delay") return acc + s.ms;
    if (s.type === "key_tap") return acc + s.dwell_ms;
    return acc;
  }, 0);

  return (
    <div className="macro-layout">
      <div className="macro-toolbar">
        <div className="row-inline">
          <MonoSelect
            compact
            minWidth={136}
            maxWidth={180}
            ariaLabel="Macro selector"
            value={activeMacro.id}
            options={config.macros.map((m) => ({ value: m.id, label: m.name }))}
            onChange={(id) => onChange({ ...config, active_macro_id: id })}
          />
          <button type="button" className="icon-btn" onClick={createMacro} aria-label="New macro">
            <Plus size={14} strokeWidth={1.75} />
          </button>
          {config.macros.length > 1 && (
            <button
              type="button"
              className="icon-btn"
              onClick={deleteMacro}
              aria-label="Delete macro"
            >
              <Trash2 size={13} strokeWidth={1.75} />
            </button>
          )}
        </div>

        <div className="row-inline">
          <MonoTooltip text={strings.tipRecord} placement="bottom">
            <button
              type="button"
              className={`btn btn-sm ${telemetry.macro_recording ? "btn-inverted" : ""}`}
              onClick={onToggleRecord}
            >
              <CircleDot size={13} strokeWidth={1.75} />
              <span>{telemetry.macro_recording ? strings.stopRecord : strings.record}</span>
            </button>
          </MonoTooltip>
          <MonoTooltip text={strings.tipPlay} placement="bottom">
            <button
              type="button"
              className={`btn btn-sm ${telemetry.macro_running ? "btn-inverted" : ""}`}
              onClick={onTogglePlay}
            >
              {telemetry.macro_running ? (
                <Square size={12} strokeWidth={2} />
              ) : (
                <Play size={12} strokeWidth={2} />
              )}
              <span>{telemetry.macro_running ? strings.stop : strings.play}</span>
            </button>
          </MonoTooltip>
        </div>

        <div className="row-inline">
          <button
            type="button"
            className="btn btn-sm"
            onClick={() =>
              addStep({
                type: "key_tap",
                id: makeStepId(),
                vk: 0x45,
                label: "E",
                dwell_ms: 30,
                extended: false,
              })
            }
          >
            {strings.addKey}
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() =>
              addStep({
                type: "mouse_click",
                id: makeStepId(),
                button: "left",
                click_kind: "single",
                x: null,
                y: null,
              })
            }
          >
            {strings.addMouse}
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => addStep({ type: "delay", id: makeStepId(), ms: 100 })}
          >
            {strings.addDelay}
          </button>
          <MonoTooltip text={strings.tipClear} placement="bottom">
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              onClick={() => updateActiveMacro((m) => ({ ...m, steps: [] }))}
            >
              {strings.clear}
            </button>
          </MonoTooltip>
        </div>
      </div>

      <div className="macro-body">
        <div className="macro-timeline">
          <div className="macro-list-head">
            <span>#</span>
            <span />
            <span>Action</span>
            <span>Detail</span>
            <span style={{ textAlign: "right" }}>Order</span>
          </div>

          <div className="macro-list">
            {activeMacro.steps.length === 0 ? (
              <div className="empty-state">
                <Clock size={22} strokeWidth={1.5} />
                <div>{strings.noSteps}</div>
              </div>
            ) : (
              activeMacro.steps.map((step, idx) => {
                const info = stepLabel(step);
                const isSelected = selectedStep?.id === step.id;
                const isExecuting = telemetry.macro_step_index === idx && telemetry.macro_running;
                return (
                  <div
                    key={step.id}
                    className="macro-row"
                    data-selected={isSelected}
                    data-executing={isExecuting}
                    onClick={() => setSelectedStepId(step.id)}
                  >
                    <span className="tabular" style={{ fontSize: 10.5, opacity: 0.65 }}>
                      {String(idx + 1).padStart(2, "0")}
                    </span>
                    <span style={{ display: "inline-flex" }}>
                      {info.kind === "mouse" ? (
                        <MousePointerClick size={13} strokeWidth={1.75} />
                      ) : info.kind === "key" ? (
                        <KeyboardIcon size={13} strokeWidth={1.75} />
                      ) : (
                        <Clock size={13} strokeWidth={1.75} />
                      )}
                    </span>
                    <span
                      style={{
                        fontWeight: 500,
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {info.title}
                    </span>
                    <span
                      className="tabular"
                      style={{
                        fontSize: 11,
                        opacity: 0.8,
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {info.detail}
                    </span>
                    <span
                      className="row-inline"
                      style={{ justifyContent: "flex-end", gap: 2 }}
                      onClick={(e) => e.stopPropagation()}
                    >
                      <button
                        type="button"
                        className="icon-btn"
                        style={{ width: 22, height: 22 }}
                        onClick={() => moveStep(idx, -1)}
                        aria-label="Move up"
                      >
                        <ArrowUp size={11} strokeWidth={1.75} />
                      </button>
                      <button
                        type="button"
                        className="icon-btn"
                        style={{ width: 22, height: 22 }}
                        onClick={() => moveStep(idx, 1)}
                        aria-label="Move down"
                      >
                        <ArrowDown size={11} strokeWidth={1.75} />
                      </button>
                      <button
                        type="button"
                        className="icon-btn"
                        style={{ width: 22, height: 22 }}
                        onClick={() => duplicateStep(idx)}
                        aria-label={strings.duplicate}
                      >
                        <Copy size={11} strokeWidth={1.75} />
                      </button>
                      <button
                        type="button"
                        className="icon-btn"
                        style={{ width: 22, height: 22 }}
                        onClick={() => deleteStep(step.id)}
                        aria-label={strings.delete}
                      >
                        <Trash2 size={11} strokeWidth={1.75} />
                      </button>
                    </span>
                  </div>
                );
              })
            )}
          </div>

          <div
            style={{
              height: 28,
              borderTop: "1px solid var(--border-subtle)",
              padding: "0 12px",
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              fontSize: 11,
              color: "var(--text-muted)",
            }}
          >
            <span className="tabular">
              {activeMacro.steps.length} {strings.steps}
            </span>
            <span className="tabular">
              {(totalDurationMs / Math.max(0.1, activeMacro.speed_multiplier) / 1000).toFixed(2)} s
            </span>
          </div>
        </div>

        <aside className="macro-side">
          <div className="section-block">
            <h2 className="section-title">{strings.stepInspector}</h2>
            {!selectedStep ? (
              <p className="section-hint">{strings.selectStep}</p>
            ) : selectedStep.type === "delay" ? (
              <div className="row">
                <span className="section-hint">Duration</span>
                <MonoStepper
                  ariaLabel="Delay ms"
                  min={1}
                  max={600000}
                  unit="MS"
                  width={116}
                  value={selectedStep.ms}
                  onChange={(ms) => updateStep({ ...selectedStep, ms })}
                />
              </div>
            ) : selectedStep.type === "mouse_click" ? (
              <>
                <div className="row">
                  <span className="section-hint">{strings.targetButton}</span>
                  <MonoSelect
                    compact
                    align="right"
                    minWidth={112}
                    ariaLabel={strings.targetButton}
                    value={selectedStep.button}
                    options={[
                      { value: "left" as MouseButtonKind, label: strings.left },
                      { value: "middle" as MouseButtonKind, label: strings.middle },
                      { value: "right" as MouseButtonKind, label: strings.right },
                    ]}
                    onChange={(button) => updateStep({ ...selectedStep, button })}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">{strings.clickType}</span>
                  <MonoSelect
                    compact
                    align="right"
                    minWidth={112}
                    ariaLabel={strings.clickType}
                    value={selectedStep.click_kind}
                    options={[
                      { value: "single" as ClickKind, label: strings.single },
                      { value: "double" as ClickKind, label: strings.double },
                    ]}
                    onChange={(click_kind) => updateStep({ ...selectedStep, click_kind })}
                  />
                </div>
                {selectedStep.x !== null && selectedStep.y !== null && (
                  <div className="row">
                    <span className="section-hint">Position</span>
                    <span className="telemetry-sub">
                      {selectedStep.x}, {selectedStep.y}
                    </span>
                  </div>
                )}
              </>
            ) : selectedStep.type === "key_tap" ? (
              <>
                <div className="row">
                  <span className="section-hint">Key</span>
                  <button
                    type="button"
                    className="keycap-pill"
                    onClick={() => onStartCaptureStepKey(selectedStep.id)}
                  >
                    {selectedStep.label}
                  </button>
                </div>
                <div className="row">
                  <span className="section-hint">{strings.dwell}</span>
                  <MonoStepper
                    ariaLabel="Macro dwell ms"
                    min={1}
                    max={5000}
                    unit="MS"
                    width={112}
                    value={selectedStep.dwell_ms}
                    onChange={(dwell_ms) => updateStep({ ...selectedStep, dwell_ms })}
                  />
                </div>
              </>
            ) : selectedStep.type === "key_down" || selectedStep.type === "key_up" ? (
              <div className="row">
                <span className="section-hint">Key</span>
                <button
                  type="button"
                  className="keycap-pill"
                  onClick={() => onStartCaptureStepKey(selectedStep.id)}
                >
                  {selectedStep.label}
                </button>
              </div>
            ) : (
              <div className="section-hint">{stepLabel(selectedStep).detail}</div>
            )}
          </div>

          <div className="section-block">
            <h2 className="section-title">{strings.playback}</h2>
            <div className="row">
              <span className="section-hint">{strings.repeat}</span>
              <div className="segmented">
                {(["once", "count", "loop"] as MacroRepeatMode["mode"][]).map((mode) => (
                  <button
                    key={mode}
                    type="button"
                    className="seg-btn"
                    data-active={activeMacro.repeat_mode.mode === mode}
                    onClick={() => {
                      const rm: MacroRepeatMode =
                        mode === "once"
                          ? { mode: "once" }
                          : mode === "count"
                          ? { mode: "count", value: 3 }
                          : { mode: "loop" };
                      updateActiveMacro((m) => ({ ...m, repeat_mode: rm }));
                    }}
                  >
                    {mode === "once"
                      ? strings.once
                      : mode === "count"
                      ? strings.count
                      : strings.loop}
                  </button>
                ))}
              </div>
            </div>

            {activeMacro.repeat_mode.mode === "count" && (
              <div className="row">
                <span className="section-hint">{strings.count}</span>
                <MonoStepper
                  ariaLabel="Repeat count"
                  min={1}
                  max={9999}
                  width={106}
                  value={activeMacro.repeat_mode.value}
                  onChange={(value) =>
                    updateActiveMacro((m) => ({
                      ...m,
                      repeat_mode: { mode: "count", value },
                    }))
                  }
                />
              </div>
            )}

            <div className="row">
              <span className="section-hint">{strings.speed}</span>
              <div className="segmented">
                {[0.5, 1, 2].map((sp) => (
                  <button
                    key={sp}
                    type="button"
                    className="seg-btn"
                    data-active={activeMacro.speed_multiplier === sp}
                    onClick={() => updateActiveMacro((m) => ({ ...m, speed_multiplier: sp }))}
                  >
                    {sp}x
                  </button>
                ))}
              </div>
            </div>

            <ToggleSwitch
              checked={config.record_delays}
              onChange={(record_delays) => onChange({ ...config, record_delays })}
              label={strings.recordDelays}
            />

            <ToggleSwitch
              checked={config.record_mouse_moves}
              onChange={(record_mouse_moves) => onChange({ ...config, record_mouse_moves })}
              label={strings.recordMoves}
            />

            <div className="row">
              <span className="section-hint">{strings.playHotkey}</span>
              <button type="button" className="keycap-pill" onClick={onStartCapturePlayHotkey}>
                {config.play_hotkey?.label ?? "--"}
              </button>
            </div>
            <div className="row">
              <span className="section-hint">{strings.recordHotkey}</span>
              <button type="button" className="keycap-pill" onClick={onStartCaptureRecordHotkey}>
                {config.record_hotkey?.label ?? "--"}
              </button>
            </div>
          </div>
        </aside>
      </div>
    </div>
  );
}
