import { type KeyboardEvent as ReactKeyboardEvent, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Check,
  CircleDot,
  Clock,
  Copy,
  Crosshair,
  GripVertical,
  Keyboard as KeyboardIcon,
  Minus,
  MousePointerClick,
  Pencil,
  Play,
  Plus,
  Square,
  Trash2,
} from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import { domEventToVk } from "../lib/vkMap";
import type {
  ClickKind,
  MacroProfileConfig,
  MacroRepeatMode,
  MacroScript,
  MacroStep,
  MouseButtonKind,
  TelemetrySnapshot,
  TriggerMode,
} from "../types/cadence";
import { MonoSelect } from "./ui/MonoSelect";
import { MonoStepper } from "./ui/MonoStepper";
import { MonoTooltip } from "./ui/MonoTooltip";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface MacroTabProps {
  config: MacroProfileConfig;
  telemetry: TelemetrySnapshot;
  recordCountdown: number | null;
  onChange: (next: MacroProfileConfig) => void;
  onTogglePlay: () => void;
  onToggleRecord: () => void;
  onStartCapturePlayHotkey: () => void;
  onStartCaptureRecordHotkey: () => void;
  onStartCaptureStepKey: (stepId: string) => void;
  onStartPickStepPoint: (stepId: string) => void;
  strings: I18nStrings;
}

function formatKeyStepLabel(step: Extract<MacroStep, { type: "key_tap" }>): string {
  const parts: string[] = [];
  if (step.ctrl) parts.push("CTRL");
  if (step.alt) parts.push("ALT");
  if (step.shift) parts.push("SHIFT");
  parts.push(step.label);
  return parts.join("+");
}

function stepSummary(step: MacroStep): {
  title: string;
  sub: string;
  kind: "mouse" | "key" | "delay";
} {
  switch (step.type) {
    case "mouse_click": {
      const btn =
        step.button === "left" ? "L-Click" : step.button === "right" ? "R-Click" : "M-Click";
      return {
        title: step.click_kind === "double" ? `${btn} (2x)` : btn,
        sub: step.x !== null && step.y !== null ? `${step.x}, ${step.y}` : "Cursor",
        kind: "mouse",
      };
    }
    case "mouse_move":
      return {
        title: "Move",
        sub: `${step.x}, ${step.y}`,
        kind: "mouse",
      };
    case "key_tap":
      return {
        title: formatKeyStepLabel(step),
        sub: `${step.dwell_ms}ms`,
        kind: "key",
      };
    case "key_down":
      return { title: `${step.label} down`, sub: "", kind: "key" };
    case "key_up":
      return { title: `${step.label} up`, sub: "", kind: "key" };
    case "delay":
      return { title: `Delay`, sub: `${step.ms}ms`, kind: "delay" };
  }
}

function getDelayAfter(step: MacroStep): number {
  return step.type === "delay" ? 0 : step.delay_after_ms;
}

function setDelayAfter(step: MacroStep, ms: number): MacroStep {
  if (step.type === "delay") return step;
  return { ...step, delay_after_ms: Math.max(0, Math.min(600_000, ms)) };
}

function getRepeat(step: MacroStep): number {
  return step.type === "key_tap" || step.type === "mouse_click" ? Math.max(1, step.repeat) : 1;
}

function setRepeat(step: MacroStep, repeat: number): MacroStep {
  if (step.type !== "key_tap" && step.type !== "mouse_click") return step;
  return { ...step, repeat: Math.max(1, Math.min(999, repeat)) };
}

let stepSeq = 1;
function makeStepId(): string {
  stepSeq += 1;
  return `step-${Date.now()}-${stepSeq}`;
}

export function MacroTab({
  config,
  telemetry,
  recordCountdown,
  onChange,
  onTogglePlay,
  onToggleRecord,
  onStartCapturePlayHotkey,
  onStartCaptureRecordHotkey,
  onStartCaptureStepKey,
  onStartPickStepPoint,
  strings,
}: MacroTabProps) {
  const [selectedStepId, setSelectedStepId] = useState<string | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [renameText, setRenameText] = useState("");
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [dragOverIndex, setDragOverIndex] = useState<number | null>(null);
  const [quickInputVal, setQuickInputVal] = useState("");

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
      jitter_enabled: false,
      jitter_ms: 0,
      default_gap_ms: 60,
    };
    onChange({
      ...config,
      active_macro_id: newScript.id,
      macros: [...config.macros, newScript],
    });
  }

  function duplicateMacro() {
    const copy: MacroScript = {
      ...JSON.parse(JSON.stringify(activeMacro)),
      id: `macro-${Date.now()}`,
      name: `${activeMacro.name} (copy)`,
    };
    onChange({
      ...config,
      active_macro_id: copy.id,
      macros: [...config.macros, copy],
    });
  }

  function commitRename() {
    const trimmed = renameText.trim();
    if (trimmed) {
      updateActiveMacro((m) => ({ ...m, name: trimmed }));
    }
    setRenaming(false);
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

  function addMouseClickStep(button: MouseButtonKind) {
    addStep({
      type: "mouse_click",
      id: makeStepId(),
      button,
      click_kind: "single",
      x: null,
      y: null,
      repeat: 1,
      delay_after_ms: activeMacro.default_gap_ms,
      enabled: true,
    });
  }

  function handleQuickKeyDown(e: ReactKeyboardEvent<HTMLInputElement>) {
    if (e.key === "Tab" || e.key === "Escape") return;
    if (e.key === "Backspace" && e.currentTarget.value === "") {
      if (activeMacro.steps.length > 0) {
        e.preventDefault();
        const last = activeMacro.steps[activeMacro.steps.length - 1];
        deleteStep(last.id);
      }
      return;
    }
    if (e.key === "Control" || e.key === "Alt" || e.key === "Shift" || e.key === "Meta") {
      return;
    }
    const mapped = domEventToVk(e.nativeEvent);
    if (!mapped) return;
    e.preventDefault();
    const isCtrl = e.ctrlKey && mapped.vk !== 0x11 && mapped.vk !== 0xa2 && mapped.vk !== 0xa3;
    const isAlt = e.altKey && mapped.vk !== 0x12 && mapped.vk !== 0xa4 && mapped.vk !== 0xa5;
    const isShift = e.shiftKey && mapped.vk !== 0x10 && mapped.vk !== 0xa0 && mapped.vk !== 0xa1;
    addStep({
      type: "key_tap",
      id: makeStepId(),
      vk: mapped.vk,
      label: mapped.label,
      dwell_ms: 25,
      extended: false,
      ctrl: isCtrl,
      alt: isAlt,
      shift: isShift,
      repeat: 1,
      delay_after_ms: activeMacro.default_gap_ms,
      enabled: true,
    });
    setQuickInputVal("");
  }

  function applyGapToAll() {
    const gap = Math.max(0, Math.min(60_000, activeMacro.default_gap_ms));
    updateActiveMacro((m) => ({
      ...m,
      steps: m.steps.map((s) => (s.type === "delay" ? s : { ...s, delay_after_ms: gap })),
    }));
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

  function reorderStep(from: number, to: number) {
    if (from === to || from < 0 || to < 0 || from >= activeMacro.steps.length || to >= activeMacro.steps.length) {
      return;
    }
    updateActiveMacro((m) => {
      const next = [...m.steps];
      const [item] = next.splice(from, 1);
      next.splice(to, 0, item);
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

  function handleListKeyDown(e: ReactKeyboardEvent<HTMLDivElement>) {
    if (!selectedStep) return;
    if (e.target instanceof HTMLInputElement) return;
    const idx = activeMacro.steps.findIndex((s) => s.id === selectedStep.id);
    if (idx < 0) return;

    if (e.key === "Delete") {
      e.preventDefault();
      deleteStep(selectedStep.id);
    } else if (e.ctrlKey && e.key.toLowerCase() === "d") {
      e.preventDefault();
      duplicateStep(idx);
    } else if (e.altKey && e.key === "ArrowUp") {
      e.preventDefault();
      moveStep(idx, -1);
    } else if (e.altKey && e.key === "ArrowDown") {
      e.preventDefault();
      moveStep(idx, 1);
    }
  }

  const totalDurationMs = activeMacro.steps.reduce((acc, s) => {
    if (!s.enabled) return acc;
    if (s.type === "delay") return acc + s.ms;
    const reps = getRepeat(s);
    const interGap = reps > 1 ? (reps - 1) * 35 : 0;
    const body = s.type === "key_tap" ? reps * s.dwell_ms + interGap : s.type === "mouse_click" ? interGap : 0;
    return acc + body + s.delay_after_ms;
  }, 0);

  return (
    <div className="macro-layout">
      <div className="macro-toolbar">
        <div className="row-inline">
          {renaming ? (
            <input
              className="input"
              style={{ width: 152, height: 25, fontSize: 11.5 }}
              value={renameText}
              autoFocus
              aria-label="Macro name"
              onChange={(e) => setRenameText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitRename();
                if (e.key === "Escape") setRenaming(false);
              }}
              onBlur={commitRename}
            />
          ) : (
            <MonoSelect
              compact
              minWidth={132}
              maxWidth={168}
              ariaLabel="Macro selector"
              value={activeMacro.id}
              options={config.macros.map((m) => ({ value: m.id, label: m.name }))}
              onChange={(id) => onChange({ ...config, active_macro_id: id })}
            />
          )}
          <MonoTooltip text={strings.renameMacro} placement="bottom">
            <button
              type="button"
              className="icon-btn"
              style={{ width: 25, height: 25 }}
              aria-label={strings.renameMacro}
              onClick={() => {
                setRenameText(activeMacro.name);
                setRenaming(true);
              }}
            >
              <Pencil size={12} strokeWidth={1.75} />
            </button>
          </MonoTooltip>
          <MonoTooltip text={strings.duplicateMacro} placement="bottom">
            <button
              type="button"
              className="icon-btn"
              style={{ width: 25, height: 25 }}
              aria-label={strings.duplicateMacro}
              onClick={duplicateMacro}
            >
              <Copy size={12} strokeWidth={1.75} />
            </button>
          </MonoTooltip>
          <button
            type="button"
            className="icon-btn"
            style={{ width: 25, height: 25 }}
            onClick={createMacro}
            aria-label="New macro"
          >
            <Plus size={13} strokeWidth={1.75} />
          </button>
          {config.macros.length > 1 && (
            <MonoTooltip text={strings.deleteMacro} placement="bottom">
              <button
                type="button"
                className="icon-btn icon-btn--danger"
                style={{ width: 25, height: 25 }}
                onClick={deleteMacro}
                aria-label={strings.deleteMacro}
              >
                <Trash2 size={12} strokeWidth={1.75} />
              </button>
            </MonoTooltip>
          )}
        </div>

        <div className="row-inline">
          <MonoTooltip text={strings.tipRecord} placement="bottom">
            <button
              type="button"
              className={`btn btn-sm ${
                telemetry.macro_recording || recordCountdown !== null ? "btn-record-active" : ""
              }`}
              onClick={onToggleRecord}
            >
              <CircleDot size={13} strokeWidth={1.75} />
              <span>
                {telemetry.macro_recording
                  ? strings.stopRecord
                  : recordCountdown !== null
                  ? `${strings.recordingIn} ${recordCountdown}s`
                  : strings.record}
              </span>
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
          <MonoTooltip text={strings.tipClear} placement="bottom">
            <button
              type="button"
              className="btn btn-sm btn-ghost btn-danger-ghost"
              onClick={() => {
                updateActiveMacro((m) => ({ ...m, steps: [] }));
                setSelectedStepId(null);
              }}
            >
              {strings.clear}
            </button>
          </MonoTooltip>
        </div>
      </div>

      {/* Quick Sequence Bar: type e, s, f directly to chain steps */}
      <div className="macro-quick-bar">
        <span className="section-hint" style={{ whiteSpace: "nowrap" }}>
          {strings.quickSeqHint}
        </span>
        <input
          type="text"
          className="macro-quick-input"
          aria-label="Quick key sequence"
          placeholder={strings.quickSeqPlaceholder}
          value={quickInputVal}
          onChange={(e) => setQuickInputVal(e.target.value)}
          onKeyDown={handleQuickKeyDown}
        />
        <button type="button" className="btn btn-sm" onClick={() => addMouseClickStep("left")}>
          {strings.addLClick}
        </button>
        <button type="button" className="btn btn-sm" onClick={() => addMouseClickStep("right")}>
          {strings.addRClick}
        </button>
        <button
          type="button"
          className="btn btn-sm"
          onClick={() => addStep({ type: "delay", id: makeStepId(), ms: 100, enabled: true })}
        >
          {strings.addDelay}
        </button>
      </div>

      <div className="macro-body">
        <div className="macro-timeline" tabIndex={0} onKeyDown={handleListKeyDown}>
          <div className="macro-list-head">
            <span />
            <span>#</span>
            <span />
            <span>Action</span>
            <span style={{ textAlign: "center" }}>Repeat</span>
            <span style={{ textAlign: "right" }}>+ms</span>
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
                const info = stepSummary(step);
                const isSelected = selectedStep?.id === step.id;
                const isExecuting = telemetry.macro_step_index === idx && telemetry.macro_running;
                const rep = getRepeat(step);
                const hasRepeat = step.type === "key_tap" || step.type === "mouse_click";
                const afterMs = getDelayAfter(step);
                return (
                  <div
                    key={step.id}
                    className="macro-row"
                    draggable
                    data-selected={isSelected}
                    data-executing={isExecuting}
                    data-muted={!step.enabled}
                    data-drag-over={dragOverIndex === idx && dragIndex !== idx}
                    onDragStart={() => setDragIndex(idx)}
                    onDragOver={(e) => {
                      e.preventDefault();
                      setDragOverIndex(idx);
                    }}
                    onDragLeave={() => setDragOverIndex(null)}
                    onDrop={() => {
                      if (dragIndex !== null) reorderStep(dragIndex, idx);
                      setDragIndex(null);
                      setDragOverIndex(null);
                    }}
                    onDragEnd={() => {
                      setDragIndex(null);
                      setDragOverIndex(null);
                    }}
                    onClick={() => setSelectedStepId(step.id)}
                  >
                    <span
                      className="row-inline"
                      style={{ gap: 2 }}
                      onClick={(e) => e.stopPropagation()}
                    >
                      <button
                        type="button"
                        className="macro-mute-btn"
                        data-enabled={step.enabled}
                        aria-label={step.enabled ? strings.stepDisabled : strings.stepEnabled}
                        aria-pressed={step.enabled}
                        onClick={() => updateStep({ ...step, enabled: !step.enabled })}
                      >
                        {step.enabled ? <Check size={10} strokeWidth={2.5} /> : null}
                      </button>
                    </span>
                    <span className="tabular row-inline" style={{ fontSize: 10, opacity: 0.6, gap: 2 }}>
                      <GripVertical size={10} strokeWidth={1.75} style={{ opacity: 0.5 }} />
                      {String(idx + 1).padStart(2, "0")}
                    </span>
                    <span style={{ display: "inline-flex" }}>
                      {info.kind === "mouse" ? (
                        <MousePointerClick size={12} strokeWidth={1.75} />
                      ) : info.kind === "key" ? (
                        <KeyboardIcon size={12} strokeWidth={1.75} />
                      ) : (
                        <Clock size={12} strokeWidth={1.75} />
                      )}
                    </span>
                    <span
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: 6,
                        minWidth: 0,
                        overflow: "hidden",
                      }}
                    >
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
                      {info.sub && (
                        <span className="telemetry-sub" style={{ fontSize: 10, flexShrink: 0 }}>
                          {info.sub}
                        </span>
                      )}
                    </span>

                    <span
                      style={{ display: "flex", justifyContent: "center" }}
                      onClick={(e) => e.stopPropagation()}
                    >
                      {hasRepeat ? (
                        <span className="macro-rep-pill">
                          <button
                            type="button"
                            className="macro-rep-btn"
                            aria-label={`Decrease repeat step ${idx + 1}`}
                            onClick={() => updateStep(setRepeat(step, rep - 1))}
                          >
                            <Minus size={9} strokeWidth={2} />
                          </button>
                          <span className="tabular" data-testid={`step-repeat-${idx}`}>
                            x{rep}
                          </span>
                          <button
                            type="button"
                            className="macro-rep-btn"
                            aria-label={`Increase repeat step ${idx + 1}`}
                            onClick={() => updateStep(setRepeat(step, rep + 1))}
                          >
                            <Plus size={9} strokeWidth={2} />
                          </button>
                        </span>
                      ) : (
                        <span className="telemetry-sub" style={{ fontSize: 10 }}>
                          —
                        </span>
                      )}
                    </span>

                    <span onClick={(e) => e.stopPropagation()}>
                      {step.type !== "delay" ? (
                        <input
                          type="number"
                          className="macro-gap-input"
                          aria-label={`Delay after step ${idx + 1}`}
                          min={0}
                          max={600000}
                          value={afterMs}
                          onChange={(e) =>
                            updateStep(setDelayAfter(step, Number(e.target.value) || 0))
                          }
                        />
                      ) : (
                        <span className="telemetry-sub" style={{ fontSize: 10 }}>
                          —
                        </span>
                      )}
                    </span>

                    <span
                      className="row-inline"
                      style={{ justifyContent: "flex-end", gap: 1 }}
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
                        className="icon-btn icon-btn--danger"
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
              height: 30,
              borderTop: "1px solid var(--border-subtle)",
              padding: "0 10px",
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
              fontSize: 11,
              color: "var(--text-muted)",
            }}
          >
            <div className="row-inline" style={{ gap: 6 }}>
              <span className="tabular">
                {activeMacro.steps.length} {strings.steps}
              </span>
              <span style={{ opacity: 0.4 }}>·</span>
              <span className="tabular">
                {(totalDurationMs / Math.max(0.1, activeMacro.speed_multiplier) / 1000).toFixed(2)} s
              </span>
            </div>

            <div className="row-inline" style={{ gap: 6 }}>
              <span style={{ fontSize: 10.5 }}>{strings.defaultGap}</span>
              <input
                type="number"
                className="macro-gap-input"
                style={{ width: 52, height: 20 }}
                aria-label={strings.defaultGap}
                min={0}
                max={60000}
                value={activeMacro.default_gap_ms}
                onChange={(e) =>
                  updateActiveMacro((m) => ({
                    ...m,
                    default_gap_ms: Math.max(0, Math.min(60_000, Number(e.target.value) || 0)),
                  }))
                }
              />
              <button
                type="button"
                className="btn btn-sm"
                style={{ height: 20, padding: "0 7px", fontSize: 10 }}
                onClick={applyGapToAll}
              >
                {strings.applyAll}
              </button>
            </div>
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
                <div className="row">
                  <span className="section-hint">{strings.cursorPosition}</span>
                  <div className="segmented">
                    <button
                      type="button"
                      className="seg-btn"
                      data-active={selectedStep.x === null || selectedStep.y === null}
                      onClick={() => updateStep({ ...selectedStep, x: null, y: null })}
                    >
                      {strings.cursorMode}
                    </button>
                    <button
                      type="button"
                      className="seg-btn"
                      data-active={selectedStep.x !== null && selectedStep.y !== null}
                      onClick={() =>
                        updateStep({
                          ...selectedStep,
                          x: selectedStep.x ?? 960,
                          y: selectedStep.y ?? 540,
                        })
                      }
                    >
                      {strings.fixedMode}
                    </button>
                  </div>
                </div>
                {selectedStep.x !== null && selectedStep.y !== null && (
                  <div className="row" style={{ gap: 6 }}>
                    <MonoStepper
                      ariaLabel="Step fixed X"
                      unit="X"
                      min={-10000}
                      max={20000}
                      step={10}
                      width={86}
                      value={selectedStep.x}
                      onChange={(x) => updateStep({ ...selectedStep, x })}
                    />
                    <MonoStepper
                      ariaLabel="Step fixed Y"
                      unit="Y"
                      min={-10000}
                      max={20000}
                      step={10}
                      width={86}
                      value={selectedStep.y}
                      onChange={(y) => updateStep({ ...selectedStep, y })}
                    />
                    <MonoTooltip text={strings.tipPick}>
                      <button
                        type="button"
                        className="icon-btn"
                        aria-label={strings.pickPoint}
                        onClick={() => onStartPickStepPoint(selectedStep.id)}
                      >
                        <Crosshair size={13} strokeWidth={1.75} />
                      </button>
                    </MonoTooltip>
                  </div>
                )}
                <div className="row">
                  <span className="section-hint">{strings.repeat}</span>
                  <MonoStepper
                    ariaLabel="Step repeat"
                    min={1}
                    max={999}
                    unit="X"
                    width={96}
                    value={selectedStep.repeat}
                    onChange={(repeat) => updateStep({ ...selectedStep, repeat })}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">Delay after</span>
                  <MonoStepper
                    ariaLabel="Step delay after ms"
                    min={0}
                    max={600000}
                    unit="MS"
                    width={106}
                    value={selectedStep.delay_after_ms}
                    onChange={(delay_after_ms) => updateStep({ ...selectedStep, delay_after_ms })}
                  />
                </div>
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
                  <span className="section-hint">Modifiers</span>
                  <div className="row-inline" style={{ gap: 4 }}>
                    {(["ctrl", "alt", "shift"] as const).map((mod) => (
                      <button
                        key={mod}
                        type="button"
                        className="macro-mod-pill"
                        data-active={selectedStep[mod]}
                        onClick={() =>
                          updateStep({ ...selectedStep, [mod]: !selectedStep[mod] })
                        }
                      >
                        {mod.toUpperCase()}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="row">
                  <span className="section-hint">{strings.repeat}</span>
                  <MonoStepper
                    ariaLabel="Step repeat"
                    min={1}
                    max={999}
                    unit="X"
                    width={96}
                    value={selectedStep.repeat}
                    onChange={(repeat) => updateStep({ ...selectedStep, repeat })}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">{strings.dwell}</span>
                  <MonoStepper
                    ariaLabel="Macro dwell ms"
                    min={1}
                    max={5000}
                    unit="MS"
                    width={106}
                    value={selectedStep.dwell_ms}
                    onChange={(dwell_ms) => updateStep({ ...selectedStep, dwell_ms })}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">Delay after</span>
                  <MonoStepper
                    ariaLabel="Step delay after ms"
                    min={0}
                    max={600000}
                    unit="MS"
                    width={106}
                    value={selectedStep.delay_after_ms}
                    onChange={(delay_after_ms) => updateStep({ ...selectedStep, delay_after_ms })}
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
              <div className="section-hint">{stepSummary(selectedStep).sub}</div>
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
              <ToggleSwitch
                checked={activeMacro.jitter_enabled}
                onChange={(jitter_enabled) =>
                  updateActiveMacro((m) => ({ ...m, jitter_enabled }))
                }
                label={strings.macroJitter}
              />
              <MonoStepper
                ariaLabel="Macro jitter ms"
                min={0}
                max={2000}
                unit="MS"
                width={86}
                disabled={!activeMacro.jitter_enabled}
                value={activeMacro.jitter_ms}
                onChange={(jitter_ms) => updateActiveMacro((m) => ({ ...m, jitter_ms }))}
              />
            </div>

            <div className="row">
              <span className="section-hint">{strings.countdown}</span>
              <div className="segmented">
                {[0, 3, 5].map((secs) => (
                  <button
                    key={secs}
                    type="button"
                    className="seg-btn"
                    data-active={config.record_countdown_secs === secs}
                    onClick={() => onChange({ ...config, record_countdown_secs: secs })}
                  >
                    {secs}s
                  </button>
                ))}
              </div>
            </div>

            <div className="row">
              <span className="section-hint">{strings.recordHotkey} mode</span>
              <div className="segmented">
                <button
                  type="button"
                  className="seg-btn"
                  data-active={!config.record_append}
                  onClick={() => onChange({ ...config, record_append: false })}
                >
                  {strings.recordReplace}
                </button>
                <button
                  type="button"
                  className="seg-btn"
                  data-active={config.record_append}
                  onClick={() => onChange({ ...config, record_append: true })}
                >
                  {strings.recordAppend}
                </button>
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
