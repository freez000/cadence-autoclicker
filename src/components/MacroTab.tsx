import {
  type KeyboardEvent as ReactKeyboardEvent,
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  ChevronRight,
  CircleDot,
  Clock,
  Copy,
  Crosshair,
  Download,
  GripVertical,
  Keyboard as KeyboardIcon,
  Layers,
  Minus,
  MousePointerClick,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Square,
  Trash2,
  Ungroup,
  Upload,
} from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import { domEventToLayoutVk, isExtendedVk } from "../lib/vkMap";
import type {
  ClickKind,
  MacroProfileConfig,
  MacroRecordMode,
  MacroRecordSessionOptions,
  MacroRepeatMode,
  MacroReplayTarget,
  MacroScript,
  MacroStep,
  MouseButtonKind,
  TelemetrySnapshot,
  TriggerMode,
  WindowEntry,
} from "../types/cadence";
import { MonoSelect } from "./ui/MonoSelect";
import { MonoStepper } from "./ui/MonoStepper";
import { MonoTooltip } from "./ui/MonoTooltip";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface MacroTabProps {
  config: MacroProfileConfig;
  telemetry: TelemetrySnapshot;
  windows: WindowEntry[];
  onRefreshWindows: () => void;
  onChange: (next: MacroProfileConfig) => void;
  onChangeDebounced?: (next: MacroProfileConfig) => void;
  onTogglePlay: () => void;
  onStartRecordSession: (options: MacroRecordSessionOptions) => void;
  onStopRecord: () => void;
  onStartCapturePlayHotkey: () => void;
  onStartCaptureRecordHotkey: () => void;
  onStartCaptureStepKey: (stepId: string) => void;
  onStartPickStepPoint: (stepId: string) => void;
  onExportSequenceFile: (macroId: string) => Promise<string | null>;
  onImportSequenceFile: () => Promise<string | null>;
  strings: I18nStrings;
}

const MAX_INLINE_GROUP_CHILDREN = 40;
const MAX_INLINE_PATH_POINTS = 40;
const PATH_POINTS_PAGE = 50;

function formatKeyStepLabel(step: Extract<MacroStep, { type: "key_tap" }>): string {
  const parts: string[] = [];
  if (step.ctrl) parts.push("CTRL");
  if (step.alt) parts.push("ALT");
  if (step.shift) parts.push("SHIFT");
  parts.push(step.label);
  return parts.join("+");
}

function stepSummary(
  step: MacroStep,
  strings: I18nStrings
): {
  title: string;
  sub: string;
  kind: "mouse" | "key" | "delay" | "group";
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
    case "mouse_path": {
      const first = step.points[0];
      const last = step.points[step.points.length - 1];
      const span =
        first && last ? ` (${first.x},${first.y} -> ${last.x},${last.y})` : "";
      return {
        title: strings.mousePath,
        sub: `${step.points.length} ${strings.pointsLabel}${span}`,
        kind: "mouse",
      };
    }
    case "group":
      return {
        title: step.name,
        sub: `${step.steps.length} ${strings.blockStepsLabel}`,
        kind: "group",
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
      return { title: "Delay", sub: `${step.ms}ms`, kind: "delay" };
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
  return step.type === "key_tap" || step.type === "mouse_click" || step.type === "group"
    ? Math.max(1, step.repeat)
    : 1;
}

function setRepeat(step: MacroStep, repeat: number): MacroStep {
  if (step.type !== "key_tap" && step.type !== "mouse_click" && step.type !== "group") return step;
  return { ...step, repeat: Math.max(1, Math.min(999, repeat)) };
}

function parseNumericText(raw: string, max: number): number | null {
  const cleaned = raw.replace(/[^\d]/g, "");
  if (cleaned === "") return 0;
  const n = Number(cleaned);
  if (!Number.isFinite(n)) return null;
  return Math.max(0, Math.min(max, n));
}

let stepSeq = 1;
function makeStepId(): string {
  stepSeq += 1;
  return `step-${Date.now()}-${stepSeq}`;
}

/** Single-pass recursive clone without double JSON stringify/parse overhead. */
function cloneStepWithNewIds(step: MacroStep): MacroStep {
  const id = makeStepId();
  if (step.type === "group") {
    return { ...step, id, steps: step.steps.map(cloneStepWithNewIds) };
  }
  if (step.type === "mouse_path") {
    return { ...step, id, points: step.points.map((pt) => ({ ...pt })) };
  }
  return { ...step, id };
}

function computeStepDurationMs(s: MacroStep): number {
  if (!s.enabled) return 0;
  if (s.type === "delay") return s.ms;
  if (s.type === "mouse_path") {
    return s.points.reduce((sum, pt) => sum + pt.dt_ms, 0) + s.delay_after_ms;
  }
  if (s.type === "group") {
    const reps = Math.max(1, s.repeat);
    const body = s.steps.reduce((sum, c) => sum + computeStepDurationMs(c), 0);
    return reps * body + (reps - 1) * 35 + s.delay_after_ms;
  }
  const reps = getRepeat(s);
  const interGap = reps > 1 ? (reps - 1) * 35 : 0;
  const body =
    s.type === "key_tap" ? reps * s.dwell_ms + interGap : s.type === "mouse_click" ? interGap : 0;
  return body + s.delay_after_ms;
}

interface MacroRowProps {
  step: MacroStep;
  idx: number;
  isSelected: boolean;
  isExecuting: boolean;
  isDragging: boolean;
  isExpanded: boolean;
  isEditingDelay: boolean;
  visibleChildrenCount: number;
  expandedIds: Set<string>;
  visiblePointsMap: ReadonlyMap<string, number>;
  strings: I18nStrings;
  registerWrapRef: (stepId: string, el: HTMLDivElement | null) => void;
  registerRowElRef: (stepId: string, el: HTMLDivElement | null) => void;
  onSelect: (stepId: string) => void;
  onToggleMute: (stepId: string) => void;
  onBeginDrag: (stepId: string, e: React.PointerEvent) => void;
  onToggleExpand: (id: string) => void;
  onAdjustRepeat: (stepId: string, delta: number) => void;
  onStartEditDelay: (stepId: string) => void;
  onEndEditDelay: () => void;
  onChangeDelay: (stepId: string, ms: number) => void;
  onDecompose: (idx: number) => void;
  onMove: (idx: number, delta: number) => void;
  onDuplicate: (idx: number) => void;
  onDelete: (stepId: string) => void;
  onUpdateGroupChildMute: (groupId: string, childIdx: number) => void;
  onDeleteGroupChild: (groupId: string, childIdx: number) => void;
  onDeletePathPoint: (ownerStepId: string, groupChildIdx: number | null, pointIdx: number) => void;
  onShowMoreChildren: (groupId: string) => void;
  onShowMorePoints: (pathId: string) => void;
}

const MacroRow = memo(function MacroRow({
  step,
  idx,
  isSelected,
  isExecuting,
  isDragging,
  isExpanded,
  isEditingDelay,
  visibleChildrenCount,
  expandedIds,
  visiblePointsMap,
  strings,
  registerWrapRef,
  registerRowElRef,
  onSelect,
  onToggleMute,
  onBeginDrag,
  onToggleExpand,
  onAdjustRepeat,
  onStartEditDelay,
  onEndEditDelay,
  onChangeDelay,
  onDecompose,
  onMove,
  onDuplicate,
  onDelete,
  onUpdateGroupChildMute,
  onDeleteGroupChild,
  onDeletePathPoint,
  onShowMoreChildren,
  onShowMorePoints,
}: MacroRowProps) {
  const info = useMemo(() => stepSummary(step, strings), [step, strings]);
  const rep = getRepeat(step);
  const hasRepeat =
    step.type === "key_tap" || step.type === "mouse_click" || step.type === "group";
  const afterMs = getDelayAfter(step);
  const isExpandable = step.type === "group" || step.type === "mouse_path";

  const bindWrapRef = useCallback(
    (el: HTMLDivElement | null) => registerWrapRef(step.id, el),
    [registerWrapRef, step.id]
  );
  const bindRowRef = useCallback(
    (el: HTMLDivElement | null) => registerRowElRef(step.id, el),
    [registerRowElRef, step.id]
  );

  return (
    <div ref={bindWrapRef} className="macro-row-wrap">
      <div
        ref={bindRowRef}
        className="macro-row"
        data-selected={isSelected}
        data-executing={isExecuting}
        data-muted={!step.enabled}
        data-dragging={isDragging}
        data-block={step.type === "group"}
        onClick={() => onSelect(step.id)}
      >
        <span
          className="row-inline"
          style={{ justifyContent: "center" }}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            className="macro-mute-btn"
            data-enabled={step.enabled}
            aria-label={step.enabled ? "Disable step" : "Enable step"}
            aria-pressed={step.enabled}
            onClick={() => onToggleMute(step.id)}
          >
            {step.enabled ? <Check size={10} strokeWidth={2.5} /> : null}
          </button>
        </span>
        <span
          className="tabular macro-drag-handle"
          data-drag-handle="true"
          aria-label={`Drag step ${idx + 1}`}
          style={{ fontSize: 10, opacity: 0.65, justifyContent: "center" }}
          onPointerDown={(e) => onBeginDrag(step.id, e)}
          onClick={(e) => e.stopPropagation()}
        >
          <GripVertical size={11} strokeWidth={1.75} />
          {String(idx + 1).padStart(2, "0")}
        </span>
        <span style={{ display: "inline-flex", justifyContent: "center" }}>
          {info.kind === "group" ? (
            <Layers size={12} strokeWidth={1.75} />
          ) : info.kind === "mouse" ? (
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
            gap: 5,
            minWidth: 0,
            overflow: "hidden",
          }}
        >
          {isExpandable && (
            <button
              type="button"
              className="macro-expand-btn"
              aria-label={isExpanded ? strings.collapseBlock : strings.expandBlock}
              aria-expanded={isExpanded}
              onClick={(e) => {
                e.stopPropagation();
                onToggleExpand(step.id);
              }}
            >
              {isExpanded ? (
                <ChevronDown size={12} strokeWidth={2} />
              ) : (
                <ChevronRight size={12} strokeWidth={2} />
              )}
            </button>
          )}
          <span
            style={{
              fontWeight: step.type === "group" ? 600 : 500,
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
                onClick={() => onAdjustRepeat(step.id, -1)}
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
                onClick={() => onAdjustRepeat(step.id, 1)}
              >
                <Plus size={9} strokeWidth={2} />
              </button>
            </span>
          ) : (
            <span className="telemetry-sub" style={{ fontSize: 10 }}>
              --
            </span>
          )}
        </span>

        <span
          style={{ display: "flex", justifyContent: "center" }}
          onClick={(e) => e.stopPropagation()}
        >
          {step.type !== "delay" ? (
            isEditingDelay ? (
              <input
                type="text"
                inputMode="numeric"
                autoFocus
                className="macro-gap-input"
                aria-label={`Delay after step ${idx + 1}`}
                value={String(afterMs)}
                onChange={(e) => {
                  const n = parseNumericText(e.target.value, 600_000);
                  if (n !== null) onChangeDelay(step.id, n);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === "Escape") {
                    e.preventDefault();
                    onEndEditDelay();
                  }
                }}
                onBlur={onEndEditDelay}
              />
            ) : (
              <button
                type="button"
                className="macro-gap-btn"
                aria-label={`Delay after step ${idx + 1}`}
                onClick={() => onStartEditDelay(step.id)}
              >
                {afterMs}
              </button>
            )
          ) : (
            <span className="telemetry-sub" style={{ fontSize: 10 }}>
              --
            </span>
          )}
        </span>

        <span
          className="row-inline"
          style={{ justifyContent: "flex-end", gap: 1 }}
          onClick={(e) => e.stopPropagation()}
        >
          {isExpandable && (
            <button
              type="button"
              className="icon-btn"
              style={{ width: 22, height: 22 }}
              onClick={() => onDecompose(idx)}
              aria-label={strings.unpackBlock}
              title={strings.unpackBlock}
            >
              <Ungroup size={11} strokeWidth={1.75} />
            </button>
          )}
          <button
            type="button"
            className="icon-btn"
            style={{ width: 22, height: 22 }}
            onClick={() => onMove(idx, -1)}
            aria-label="Move up"
          >
            <ArrowUp size={11} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="icon-btn"
            style={{ width: 22, height: 22 }}
            onClick={() => onMove(idx, 1)}
            aria-label="Move down"
          >
            <ArrowDown size={11} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="icon-btn"
            style={{ width: 22, height: 22 }}
            onClick={() => onDuplicate(idx)}
            aria-label={strings.duplicate}
          >
            <Copy size={11} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="icon-btn icon-btn--danger"
            style={{ width: 22, height: 22 }}
            onClick={() => onDelete(step.id)}
            aria-label={strings.delete}
          >
            <Trash2 size={11} strokeWidth={1.75} />
          </button>
        </span>
      </div>

      {isExpanded && step.type === "group" && (
        <div className="macro-block-drawer">
          {step.steps.slice(0, visibleChildrenCount).map((child, ci) => {
            const ciInfo = stepSummary(child, strings);
            const childIsPath = child.type === "mouse_path";
            const childExpanded = childIsPath && expandedIds.has(child.id);
            const childPtsLimit = visiblePointsMap.get(child.id) ?? MAX_INLINE_PATH_POINTS;
            const visiblePts = childIsPath ? child.points.slice(0, childPtsLimit) : [];
            return (
              <div key={child.id}>
                <div className="macro-child-row" data-muted={!child.enabled}>
                  <button
                    type="button"
                    className="macro-mute-btn"
                    data-enabled={child.enabled}
                    aria-label={child.enabled ? "Disable step" : "Enable step"}
                    aria-pressed={child.enabled}
                    onClick={() => onUpdateGroupChildMute(step.id, ci)}
                  >
                    {child.enabled ? <Check size={9} strokeWidth={2.5} /> : null}
                  </button>
                  <span className="tabular telemetry-sub" style={{ fontSize: 10 }}>
                    {String(idx + 1).padStart(2, "0")}.{ci + 1}
                  </span>
                  <span style={{ display: "inline-flex", justifyContent: "center" }}>
                    {ciInfo.kind === "mouse" ? (
                      <MousePointerClick size={11} strokeWidth={1.75} />
                    ) : ciInfo.kind === "key" ? (
                      <KeyboardIcon size={11} strokeWidth={1.75} />
                    ) : (
                      <Clock size={11} strokeWidth={1.75} />
                    )}
                  </span>
                  <span className="macro-child-title">
                    {childIsPath && (
                      <button
                        type="button"
                        className="macro-expand-btn"
                        aria-label={childExpanded ? strings.collapseBlock : strings.expandBlock}
                        aria-expanded={childExpanded}
                        onClick={() => onToggleExpand(child.id)}
                      >
                        {childExpanded ? (
                          <ChevronDown size={11} strokeWidth={2} />
                        ) : (
                          <ChevronRight size={11} strokeWidth={2} />
                        )}
                      </button>
                    )}
                    <span>{ciInfo.title}</span>
                    {ciInfo.sub && (
                      <span className="telemetry-sub" style={{ fontSize: 10 }}>
                        {ciInfo.sub}
                      </span>
                    )}
                    {getRepeat(child) > 1 && (
                      <span className="telemetry-sub" style={{ fontSize: 10 }}>
                        x{getRepeat(child)}
                      </span>
                    )}
                  </span>
                  <span className="tabular telemetry-sub" style={{ fontSize: 10, textAlign: "right" }}>
                    {getDelayAfter(child) > 0 ? `+${getDelayAfter(child)}ms` : ""}
                  </span>
                  <button
                    type="button"
                    className="icon-btn icon-btn--danger"
                    style={{ width: 20, height: 20 }}
                    aria-label={strings.delete}
                    onClick={() => onDeleteGroupChild(step.id, ci)}
                  >
                    <Trash2 size={10} strokeWidth={1.75} />
                  </button>
                </div>
                {childIsPath && childExpanded && (
                  <div className="macro-block-drawer macro-block-drawer--nested">
                    {visiblePts.map((pt, pi) => (
                      <div key={`${child.id}-p-${pi}`} className="macro-point-row">
                        <span className="tabular telemetry-sub" style={{ fontSize: 9.5 }}>
                          #{pi + 1}
                        </span>
                        <span className="tabular">
                          {pt.x}, {pt.y}
                        </span>
                        <span className="tabular telemetry-sub" style={{ fontSize: 10 }}>
                          +{pt.dt_ms}ms
                        </span>
                        <button
                          type="button"
                          className="icon-btn icon-btn--danger"
                          style={{ width: 18, height: 18 }}
                          aria-label={strings.delete}
                          onClick={() => onDeletePathPoint(step.id, ci, pi)}
                        >
                          <Trash2 size={9} strokeWidth={1.75} />
                        </button>
                      </div>
                    ))}
                    {child.points.length > childPtsLimit && (
                      <button
                        type="button"
                        className="btn btn-sm btn-ghost"
                        style={{ height: 22, fontSize: 10.5, alignSelf: "flex-start" }}
                        onClick={() => onShowMorePoints(child.id)}
                      >
                        {strings.showAllPoints} +{Math.min(PATH_POINTS_PAGE, child.points.length - childPtsLimit)} / {child.points.length} {strings.pointsLabel}
                      </button>
                    )}
                  </div>
                )}
              </div>
            );
          })}
          {step.steps.length > visibleChildrenCount && (
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              style={{ height: 22, fontSize: 10.5, alignSelf: "flex-start", marginTop: 2 }}
              onClick={() => onShowMoreChildren(step.id)}
            >
              +{Math.min(MAX_INLINE_GROUP_CHILDREN, step.steps.length - visibleChildrenCount)} / {step.steps.length} {strings.blockStepsLabel}
            </button>
          )}
        </div>
      )}

      {isExpanded && step.type === "mouse_path" && (() => {
        const ptsLimit = visiblePointsMap.get(step.id) ?? MAX_INLINE_PATH_POINTS;
        return (
          <div className="macro-block-drawer">
            {step.points.slice(0, ptsLimit).map((pt, pi) => (
              <div key={`${step.id}-p-${pi}`} className="macro-point-row">
                <span className="tabular telemetry-sub" style={{ fontSize: 10 }}>
                  {String(idx + 1).padStart(2, "0")}.{pi + 1}
                </span>
                <span className="tabular">
                  {pt.x}, {pt.y}
                </span>
                <span className="tabular telemetry-sub" style={{ fontSize: 10 }}>
                  +{pt.dt_ms}ms
                </span>
                <button
                  type="button"
                  className="icon-btn icon-btn--danger"
                  style={{ width: 18, height: 18 }}
                  aria-label={strings.delete}
                  onClick={() => onDeletePathPoint(step.id, null, pi)}
                >
                  <Trash2 size={9} strokeWidth={1.75} />
                </button>
              </div>
            ))}
            {step.points.length > ptsLimit && (
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                style={{ height: 22, fontSize: 10.5, alignSelf: "flex-start" }}
                onClick={() => onShowMorePoints(step.id)}
              >
                {strings.showAllPoints} +{Math.min(PATH_POINTS_PAGE, step.points.length - ptsLimit)} / {step.points.length} {strings.pointsLabel}
              </button>
            )}
          </div>
        );
      })()}
    </div>
  );
});

export const MacroTab = memo(function MacroTab({
  config,
  telemetry,
  windows,
  onRefreshWindows,
  onChange,
  onChangeDebounced,
  onTogglePlay,
  onStartRecordSession,
  onStopRecord,
  onStartCapturePlayHotkey,
  onStartCaptureRecordHotkey,
  onStartCaptureStepKey,
  onStartPickStepPoint,
  onExportSequenceFile,
  onImportSequenceFile,
  strings,
}: MacroTabProps) {
  const [selectedStepId, setSelectedStepId] = useState<string | null>(null);
  const [editingDelayStepId, setEditingDelayStepId] = useState<string | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [renameText, setRenameText] = useState("");
  const [quickInputVal, setQuickInputVal] = useState("");
  const [expandedIds, setExpandedIds] = useState<Set<string>>(() => new Set());
  const [visibleChildrenMap, setVisibleChildrenMap] = useState<Map<string, number>>(() => new Map());
  const [visiblePointsMap, setVisiblePointsMap] = useState<Map<string, number>>(() => new Map());
  const [fileToast, setFileToast] = useState<{ text: string; isError?: boolean } | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  // Record sub-menu popover state (mode persisted in config.record_mode)
  const [recMenuOpen, setRecMenuOpen] = useState(false);
  const [recTargetHwnd, setRecTargetHwnd] = useState<number | null>(null);
  const [blockNameDraft, setBlockNameDraft] = useState<string>("");
  const recWrapRef = useRef<HTMLDivElement | null>(null);

  // Live-moving pointer-event drag-and-drop (direct rAF transform, zero per-move React re-render)
  const [dragPreviewSteps, setDragPreviewSteps] = useState<MacroStep[] | null>(null);
  const [dragActiveId, setDragActiveId] = useState<string | null>(null);
  const wrapRefs = useRef<Map<string, HTMLDivElement>>(new Map());
  const rowElRefs = useRef<Map<string, HTMLDivElement>>(new Map());
  const dragPreviewRef = useRef<MacroStep[] | null>(null);
  const dragActiveIdRef = useRef<string | null>(null);
  const dragAnchorYRef = useRef<number>(0);
  const dragPendingOffsetRef = useRef<number>(0);
  const dragRafRef = useRef<number | null>(null);
  const dragCleanupRef = useRef<(() => void) | null>(null);

  const configRef = useRef(config);
  const onChangeRef = useRef(onChange);
  const onChangeDebouncedRef = useRef(onChangeDebounced ?? onChange);
  configRef.current = config;
  onChangeRef.current = onChange;
  onChangeDebouncedRef.current = onChangeDebounced ?? onChange;

  const recMode: MacroRecordMode = config.record_mode ?? "live";
  const activeMacro =
    config.macros.find((m) => m.id === config.active_macro_id) ?? config.macros[0];
  const activeMacroRef = useRef(activeMacro);
  activeMacroRef.current = activeMacro;
  const displaySteps = dragPreviewSteps ?? activeMacro.steps;
  const selectedStep =
    activeMacro.steps.find((s) => s.id === selectedStepId) ?? activeMacro.steps[0] ?? null;

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
    };
  }, []);

  function showToast(text: string, isError = false) {
    setFileToast({ text, isError });
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setFileToast(null);
      toastTimerRef.current = null;
    }, 3200);
  }

  const toggleExpand = useCallback((id: string) => {
    setExpandedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const handleShowMoreChildren = useCallback((groupId: string) => {
    setVisibleChildrenMap((prev) => {
      const next = new Map(prev);
      next.set(groupId, (prev.get(groupId) ?? MAX_INLINE_GROUP_CHILDREN) + MAX_INLINE_GROUP_CHILDREN);
      return next;
    });
  }, []);

  const handleShowMorePoints = useCallback((pathId: string) => {
    setVisiblePointsMap((prev) => {
      const next = new Map(prev);
      next.set(pathId, (prev.get(pathId) ?? MAX_INLINE_PATH_POINTS) + PATH_POINTS_PAGE);
      return next;
    });
  }, []);

  const registerWrapRef = useCallback((stepId: string, el: HTMLDivElement | null) => {
    if (el) wrapRefs.current.set(stepId, el);
    else wrapRefs.current.delete(stepId);
  }, []);

  const registerRowElRef = useCallback((stepId: string, el: HTMLDivElement | null) => {
    if (el) rowElRefs.current.set(stepId, el);
    else rowElRefs.current.delete(stepId);
  }, []);

  const updateActiveMacroStable = useCallback(
    (updater: (m: MacroScript) => MacroScript, debounced = false) => {
      const cfg = configRef.current;
      const activeId = activeMacroRef.current.id;
      const macros = cfg.macros.map((m) => (m.id === activeId ? updater(m) : m));
      const emit = debounced ? onChangeDebouncedRef.current : onChangeRef.current;
      emit({ ...cfg, macros });
    },
    []
  );

  // Resolve target window strictly against LIVE windows (ignore stale/dead HWNDs).
  const liveRecWin =
    (recTargetHwnd ? windows.find((w) => w.hwnd === recTargetHwnd) : undefined) ??
    (activeMacro.captured_window_hwnd
      ? windows.find((w) => w.hwnd === activeMacro.captured_window_hwnd)
      : undefined) ??
    (activeMacro.captured_window_label
      ? windows.find(
          (w) =>
            (w.process_name && w.process_name === activeMacro.captured_window_label) ||
            w.title === activeMacro.captured_window_label
        )
      : undefined) ??
    null;

  useEffect(() => {
    setRecTargetHwnd(activeMacro.captured_window_hwnd ?? null);
    setExpandedIds(new Set());
    setVisibleChildrenMap(new Map());
    setVisiblePointsMap(new Map());
    setEditingDelayStepId(null);
  }, [activeMacro.id]);

  useEffect(() => {
    if (activeMacro.steps.length === 0) {
      setExpandedIds((prev) => (prev.size === 0 ? prev : new Set()));
      setVisibleChildrenMap((prev) => (prev.size === 0 ? prev : new Map()));
      setVisiblePointsMap((prev) => (prev.size === 0 ? prev : new Map()));
    }
  }, [activeMacro.steps.length]);

  useEffect(() => {
    if (selectedStep && selectedStep.type === "group") {
      setBlockNameDraft(selectedStep.name);
    }
  }, [selectedStep?.id, selectedStep?.type === "group" ? selectedStep.name : ""]);

  const isCountingDown =
    telemetry.record_countdown_secs !== null && telemetry.record_countdown_secs > 0;
  const isRecBusy = telemetry.macro_recording || isCountingDown;

  // Close record popover on outside click or Escape
  useEffect(() => {
    if (!recMenuOpen) return;
    function onDocDown(e: MouseEvent) {
      if (recWrapRef.current && !recWrapRef.current.contains(e.target as Node)) {
        setRecMenuOpen(false);
      }
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") setRecMenuOpen(false);
    }
    document.addEventListener("mousedown", onDocDown);
    window.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDocDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [recMenuOpen]);

  const updateActiveMacro = useCallback(
    (updater: (m: MacroScript) => MacroScript) => updateActiveMacroStable(updater, false),
    [updateActiveMacroStable]
  );

  const updateActiveMacroDebounced = useCallback(
    (updater: (m: MacroScript) => MacroScript) => updateActiveMacroStable(updater, true),
    [updateActiveMacroStable]
  );

  const updateStep = useCallback(
    (next: MacroStep, debounced = false) => {
      updateActiveMacroStable(
        (m) => ({ ...m, steps: m.steps.map((s) => (s.id === next.id ? next : s)) }),
        debounced
      );
    },
    [updateActiveMacroStable]
  );

  const deleteStep = useCallback(
    (id: string) => {
      updateActiveMacroStable((m) => ({ ...m, steps: m.steps.filter((s) => s.id !== id) }));
      setSelectedStepId((prev) => (prev === id ? null : prev));
      setEditingDelayStepId((prev) => (prev === id ? null : prev));
    },
    [updateActiveMacroStable]
  );

  const moveStep = useCallback(
    (index: number, delta: number) => {
      const steps = activeMacroRef.current.steps;
      const target = index + delta;
      if (target < 0 || target >= steps.length) return;
      updateActiveMacroStable((m) => {
        const next = [...m.steps];
        const [item] = next.splice(index, 1);
        next.splice(target, 0, item);
        return { ...m, steps: next };
      });
    },
    [updateActiveMacroStable]
  );

  const duplicateStep = useCallback(
    (index: number) => {
      const orig = activeMacroRef.current.steps[index];
      if (!orig) return;
      const copy = cloneStepWithNewIds(orig);
      updateActiveMacroStable((m) => {
        const next = [...m.steps];
        next.splice(index + 1, 0, copy);
        return { ...m, steps: next };
      });
      setSelectedStepId(copy.id);
    },
    [updateActiveMacroStable]
  );

  const decomposeStepAt = useCallback(
    (index: number) => {
      const target = activeMacroRef.current.steps[index];
      if (!target) return;
      let expanded: MacroStep[] = [];
      if (target.type === "group") {
        expanded = target.steps.map((c) => {
          const cloned = cloneStepWithNewIds(c);
          return target.enabled ? cloned : { ...cloned, enabled: false };
        });
        if (expanded.length > 0 && target.delay_after_ms > 0) {
          const last = expanded[expanded.length - 1];
          if (last.type !== "delay") {
            expanded[expanded.length - 1] = {
              ...last,
              delay_after_ms: Math.min(600_000, last.delay_after_ms + target.delay_after_ms),
            };
          }
        }
      } else if (target.type === "mouse_path") {
        if (target.points.length === 0) {
          deleteStep(target.id);
          return;
        }
        expanded = target.points.map((pt, i) => ({
          type: "mouse_move" as const,
          id: makeStepId(),
          x: pt.x,
          y: pt.y,
          delay_after_ms:
            i + 1 < target.points.length ? target.points[i + 1].dt_ms : target.delay_after_ms,
          enabled: target.enabled,
        }));
      } else {
        return;
      }
      updateActiveMacroStable((m) => {
        const next = [...m.steps];
        next.splice(index, 1, ...expanded);
        return { ...m, steps: next };
      });
      setExpandedIds((prev) => {
        const next = new Set(prev);
        next.delete(target.id);
        return next;
      });
      setSelectedStepId(expanded[0]?.id ?? null);
    },
    [deleteStep, updateActiveMacroStable]
  );

  const handleToggleMute = useCallback(
    (stepId: string) => {
      updateActiveMacroStable((m) => ({
        ...m,
        steps: m.steps.map((s) => (s.id === stepId ? { ...s, enabled: !s.enabled } : s)),
      }));
    },
    [updateActiveMacroStable]
  );

  const handleAdjustRepeat = useCallback(
    (stepId: string, delta: number) => {
      updateActiveMacroStable((m) => ({
        ...m,
        steps: m.steps.map((s) =>
          s.id === stepId ? setRepeat(s, getRepeat(s) + delta) : s
        ),
      }));
    },
    [updateActiveMacroStable]
  );

  const handleStartEditDelay = useCallback((stepId: string) => {
    setEditingDelayStepId(stepId);
  }, []);

  const handleEndEditDelay = useCallback(() => {
    setEditingDelayStepId(null);
  }, []);

  const handleChangeDelay = useCallback(
    (stepId: string, ms: number) => {
      updateActiveMacroStable(
        (m) => ({
          ...m,
          steps: m.steps.map((s) => (s.id === stepId ? setDelayAfter(s, ms) : s)),
        }),
        true
      );
    },
    [updateActiveMacroStable]
  );

  const handleUpdateGroupChildMute = useCallback(
    (groupId: string, childIdx: number) => {
      updateActiveMacroStable((m) => ({
        ...m,
        steps: m.steps.map((s) =>
          s.id === groupId && s.type === "group"
            ? {
                ...s,
                steps: s.steps.map((c, i) =>
                  i === childIdx ? { ...c, enabled: !c.enabled } : c
                ),
              }
            : s
        ),
      }));
    },
    [updateActiveMacroStable]
  );

  const handleDeleteGroupChild = useCallback(
    (groupId: string, childIdx: number) => {
      updateActiveMacroStable((m) => ({
        ...m,
        steps: m.steps.flatMap((s) => {
          if (s.id !== groupId || s.type !== "group") return [s];
          const nextSteps = s.steps.filter((_, i) => i !== childIdx);
          return nextSteps.length === 0 ? [] : [{ ...s, steps: nextSteps }];
        }),
      }));
    },
    [updateActiveMacroStable]
  );

  const handleDeletePathPoint = useCallback(
    (ownerStepId: string, groupChildIdx: number | null, pointIdx: number) => {
      updateActiveMacroStable((m) => ({
        ...m,
        steps: m.steps.flatMap((s) => {
          if (s.id !== ownerStepId) return [s];
          if (groupChildIdx === null && s.type === "mouse_path") {
            const nextPts = s.points.filter((_, i) => i !== pointIdx);
            return nextPts.length === 0 ? [] : [{ ...s, points: nextPts }];
          }
          if (groupChildIdx !== null && s.type === "group") {
            const nextSteps = s.steps.flatMap((c, ci) => {
              if (ci !== groupChildIdx || c.type !== "mouse_path") return [c];
              const nextPts = c.points.filter((_, i) => i !== pointIdx);
              return nextPts.length === 0 ? [] : [{ ...c, points: nextPts }];
            });
            return nextSteps.length === 0 ? [] : [{ ...s, steps: nextSteps }];
          }
          return [s];
        }),
      }));
    },
    [updateActiveMacroStable]
  );

  const beginPointerDrag = useCallback(
    (stepId: string, e: React.PointerEvent) => {
      e.preventDefault();
      e.stopPropagation();
      dragCleanupRef.current?.();
      const initial = [...activeMacroRef.current.steps];
      dragPreviewRef.current = initial;
      dragActiveIdRef.current = stepId;
      const startRect = wrapRefs.current.get(stepId)?.getBoundingClientRect();
      const startY = Number.isFinite(e.clientY)
        ? e.clientY
        : startRect
          ? startRect.top + startRect.height / 2
          : 0;
      dragAnchorYRef.current = startY;
      dragPendingOffsetRef.current = 0;
      setDragPreviewSteps(initial);
      setDragActiveId(stepId);

      const applyTransform = () => {
        dragRafRef.current = null;
        const activeId = dragActiveIdRef.current;
        if (!activeId) return;
        const el = rowElRefs.current.get(activeId);
        if (el) {
          el.style.transform = `translateY(${dragPendingOffsetRef.current}px)`;
        }
      };

      const onMove = (ev: PointerEvent) => {
        const initialList = dragPreviewRef.current;
        const activeId = dragActiveIdRef.current;
        if (!initialList || !activeId) return;
        let list: MacroStep[] = initialList;
        const y = ev.clientY;
        if (!Number.isFinite(y)) return;

        let curIdx = list.findIndex((s) => s.id === activeId);
        if (curIdx < 0) return;

        let changed = false;
        while (y > dragAnchorYRef.current && curIdx < list.length - 1) {
          const nextEl = wrapRefs.current.get(list[curIdx + 1].id);
          if (!nextEl) break;
          const r = nextEl.getBoundingClientRect();
          const mid = r.top + r.height / 2;
          if (y <= mid) break;
          const nextList = [...list];
          const [item] = nextList.splice(curIdx, 1);
          nextList.splice(curIdx + 1, 0, item);
          list = nextList;
          curIdx += 1;
          dragAnchorYRef.current += r.height;
          changed = true;
        }
        while (y < dragAnchorYRef.current && curIdx > 0) {
          const prevEl = wrapRefs.current.get(list[curIdx - 1].id);
          if (!prevEl) break;
          const r = prevEl.getBoundingClientRect();
          const mid = r.top + r.height / 2;
          if (y >= mid) break;
          const nextList = [...list];
          const [item] = nextList.splice(curIdx, 1);
          nextList.splice(curIdx - 1, 0, item);
          list = nextList;
          curIdx -= 1;
          dragAnchorYRef.current -= r.height;
          changed = true;
        }

        if (changed) {
          dragPreviewRef.current = list;
          setDragPreviewSteps(list);
        }
        dragPendingOffsetRef.current = y - dragAnchorYRef.current;
        if (dragRafRef.current === null) {
          dragRafRef.current = window.requestAnimationFrame(applyTransform);
        }
      };

      const clearActiveTransform = () => {
        if (dragRafRef.current !== null) {
          window.cancelAnimationFrame(dragRafRef.current);
          dragRafRef.current = null;
        }
        const activeId = dragActiveIdRef.current;
        if (activeId) {
          const el = rowElRefs.current.get(activeId);
          if (el) el.style.transform = "";
        }
      };

      const cleanup = () => {
        clearActiveTransform();
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onUp);
        dragCleanupRef.current = null;
      };

      const onUp = () => {
        const finalSteps = dragPreviewRef.current;
        cleanup();
        dragPreviewRef.current = null;
        dragActiveIdRef.current = null;
        setDragPreviewSteps(null);
        setDragActiveId(null);
        if (finalSteps) {
          updateActiveMacroStable((m) => ({ ...m, steps: finalSteps }));
        }
      };

      dragCleanupRef.current = cleanup;
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onUp);
    },
    [updateActiveMacroStable]
  );

  function createMacro() {
    const idx = config.macros.length + 1;
    const newScript: MacroScript = {
      id: `macro-${Date.now()}`,
      name: `${strings.sequencePrefix} ${idx}`,
      steps: [],
      repeat_mode: { mode: "once" },
      speed_multiplier: 1.0,
      jitter_enabled: false,
      jitter_ms: 0,
      default_gap_ms: 60,
      replay_target: "direct",
      captured_window_hwnd: null,
      captured_window_label: null,
    };
    onChange({
      ...config,
      active_macro_id: newScript.id,
      macros: [...config.macros, newScript],
    });
  }

  function duplicateMacro() {
    const copy: MacroScript = {
      ...structuredClone(activeMacro),
      id: `macro-${Date.now()}`,
      name: `${activeMacro.name} (${strings.copySuffix})`,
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
    const mapped = domEventToLayoutVk(e.nativeEvent);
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
      extended: isExtendedVk(mapped.vk),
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
    const apply = (s: MacroStep): MacroStep => {
      if (s.type === "delay") return s;
      if (s.type === "group") {
        return { ...s, steps: s.steps.map(apply) };
      }
      return { ...s, delay_after_ms: gap };
    };
    updateActiveMacro((m) => ({
      ...m,
      steps: m.steps.map(apply),
    }));
  }

  function wrapAllStepsAsBlock() {
    if (activeMacro.steps.length < 2) return;
    const flatChildren: MacroStep[] = [];
    for (const s of activeMacro.steps) {
      if (s.type === "group") {
        flatChildren.push(...s.steps.map(cloneStepWithNewIds));
      } else {
        flatChildren.push(cloneStepWithNewIds(s));
      }
    }
    const block: MacroStep = {
      type: "group",
      id: makeStepId(),
      name: `${strings.blockLabel} 1`,
      steps: flatChildren,
      repeat: 1,
      delay_after_ms: 0,
      enabled: true,
    };
    updateActiveMacro((m) => ({ ...m, steps: [block] }));
    setSelectedStepId(block.id);
    setExpandedIds((prev) => new Set(prev).add(block.id));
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

  function launchRecording() {
    if (recMode === "window" && !liveRecWin) return;
    const targetHwnd = recMode === "window" && liveRecWin ? liveRecWin.hwnd : null;
    const targetLabel =
      recMode === "window" && liveRecWin ? liveRecWin.process_name || liveRecWin.title : null;
    setRecMenuOpen(false);
    (document.activeElement as HTMLElement | null)?.blur?.();
    onStartRecordSession({
      mode: recMode,
      target_hwnd: targetHwnd,
      target_label: targetLabel,
      countdown_secs: config.record_countdown_secs,
      record_delays: config.record_delays,
      record_mouse_moves: config.record_mouse_moves,
      append: config.record_append,
      as_block: config.record_as_block,
    });
  }

  const totalDurationMs = useMemo(
    () => activeMacro.steps.reduce((acc, s) => acc + computeStepDurationMs(s), 0),
    [activeMacro.steps]
  );

  const macroOptions = useMemo(
    () => config.macros.map((m) => ({ value: m.id, label: m.name })),
    [config.macros]
  );

  const windowOptions = useMemo(
    () =>
      windows.map((w) => ({
        value: String(w.hwnd),
        label: w.title,
        sublabel: w.process_name || undefined,
      })),
    [windows]
  );

  const stopKeyLabel = config.record_hotkey?.label ?? "F9";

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
              options={macroOptions}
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
          <span className="macro-toolbar-sep" aria-hidden="true" />
          <MonoTooltip text={strings.importSequence} placement="bottom">
            <button
              type="button"
              className="icon-btn"
              style={{ width: 25, height: 25 }}
              aria-label={strings.importSequence}
              onClick={async () => {
                try {
                  const res = await onImportSequenceFile();
                  if (res) showToast(`${strings.importedFile}: ${res}`);
                } catch (err) {
                  showToast(String(err), true);
                }
              }}
            >
              <Upload size={12} strokeWidth={1.75} />
            </button>
          </MonoTooltip>
          <MonoTooltip text={strings.exportSequence} placement="bottom">
            <button
              type="button"
              className="icon-btn"
              style={{ width: 25, height: 25 }}
              aria-label={strings.exportSequence}
              onClick={async () => {
                try {
                  const res = await onExportSequenceFile(activeMacro.id);
                  if (res) showToast(`${strings.exportedFile}: ${res}`);
                } catch (err) {
                  showToast(String(err), true);
                }
              }}
            >
              <Download size={12} strokeWidth={1.75} />
            </button>
          </MonoTooltip>
          {fileToast && (
            <span
              className="macro-file-toast"
              data-error={Boolean(fileToast.isError)}
              role="status"
            >
              {fileToast.text}
            </span>
          )}
        </div>

        <div className="row-inline">
          <div className="macro-rec-wrap" ref={recWrapRef}>
            <MonoTooltip text={strings.tipRecord} placement="bottom">
              <button
                type="button"
                className={`btn btn-sm ${isRecBusy ? "btn-record-active" : ""}`}
                aria-expanded={recMenuOpen}
                onClick={() => {
                  if (isRecBusy) {
                    onStopRecord();
                    return;
                  }
                  const next = !recMenuOpen;
                  setRecMenuOpen(next);
                  if (next) {
                    onRefreshWindows();
                    if (activeMacro.captured_window_hwnd && !recTargetHwnd) {
                      setRecTargetHwnd(activeMacro.captured_window_hwnd);
                    }
                  }
                }}
              >
                <CircleDot size={13} strokeWidth={1.75} />
                <span>
                  {telemetry.macro_recording
                    ? `${strings.stopRecord} (${stopKeyLabel})`
                    : isCountingDown
                    ? `${strings.recordingIn} ${telemetry.record_countdown_secs}s`
                    : strings.record}
                </span>
              </button>
            </MonoTooltip>

            {recMenuOpen && (
              <div className="macro-rec-popover" role="dialog" aria-label={strings.record}>
                <div className="segmented" style={{ width: "100%" }}>
                  <button
                    type="button"
                    className="seg-btn"
                    style={{ flex: 1 }}
                    data-active={recMode === "live"}
                    onClick={() => onChange({ ...config, record_mode: "live" })}
                  >
                    {strings.recordLive}
                  </button>
                  <button
                    type="button"
                    className="seg-btn"
                    style={{ flex: 1 }}
                    data-active={recMode === "window"}
                    onClick={() => {
                      onChange({ ...config, record_mode: "window" });
                      onRefreshWindows();
                    }}
                  >
                    {strings.recordWindow}
                  </button>
                </div>

                {recMode === "window" && (
                  <div className="row" style={{ gap: 6 }}>
                    <MonoSelect
                      compact
                      minWidth={210}
                      maxWidth={228}
                      ariaLabel={strings.selectGameWindow}
                      placeholder={strings.selectGameWindow}
                      value={liveRecWin ? String(liveRecWin.hwnd) : ""}
                      options={windowOptions}
                      onChange={(val) => setRecTargetHwnd(val ? Number(val) : null)}
                    />
                    <button
                      type="button"
                      className="icon-btn"
                      style={{ width: 25, height: 25 }}
                      aria-label={strings.refresh}
                      onClick={onRefreshWindows}
                    >
                      <RefreshCw size={11} strokeWidth={1.75} />
                    </button>
                  </div>
                )}

                <div className="row">
                  <span className="section-hint">{strings.stopKey}</span>
                  <button
                    type="button"
                    className="keycap-pill"
                    onClick={() => {
                      setRecMenuOpen(false);
                      onStartCaptureRecordHotkey();
                    }}
                  >
                    {stopKeyLabel}
                  </button>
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
                  <span className="section-hint">Mode</span>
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

                <ToggleSwitch
                  checked={config.record_as_block}
                  onChange={(record_as_block) => onChange({ ...config, record_as_block })}
                  label={strings.recordAsBlock}
                />

                <p className="macro-rec-note">
                  <span className="macro-rec-dot" aria-hidden="true" />
                  <span>{strings.recHintPrefix}</span>
                  <span className="keycap-pill macro-rec-key">{stopKeyLabel}</span>
                  <span>{strings.recHintSuffix}</span>
                </p>

                <button
                  type="button"
                  className="btn btn-sm btn-record-start"
                  disabled={recMode === "window" && !liveRecWin}
                  onClick={launchRecording}
                >
                  <CircleDot size={12} strokeWidth={2} />
                  <span>{strings.startCapture}</span>
                </button>
              </div>
            )}
          </div>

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

      <div className="macro-body">
        <div className="macro-timeline" tabIndex={0} onKeyDown={handleListKeyDown}>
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
              onChange={() => setQuickInputVal("")}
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
            {activeMacro.steps.length >= 2 && (
              <MonoTooltip text={strings.groupAllSteps} placement="bottom">
                <button
                  type="button"
                  className="icon-btn"
                  style={{ width: 25, height: 25 }}
                  aria-label={strings.groupAllSteps}
                  onClick={wrapAllStepsAsBlock}
                >
                  <Layers size={12} strokeWidth={1.75} />
                </button>
              </MonoTooltip>
            )}
          </div>

          <div className="macro-list-head">
            <span />
            <span style={{ textAlign: "center" }}>#</span>
            <span />
            <span>Action</span>
            <span style={{ textAlign: "center" }}>Repeat</span>
            <span style={{ textAlign: "center" }}>+ms</span>
            <span style={{ textAlign: "right" }}>Order</span>
          </div>

          <div className="macro-list">
            {displaySteps.length === 0 ? (
              <div className="empty-state">
                <Clock size={22} strokeWidth={1.5} />
                <div>{strings.noSteps}</div>
              </div>
            ) : (
              displaySteps.map((step, idx) => (
                <MacroRow
                  key={step.id}
                  step={step}
                  idx={idx}
                  isSelected={selectedStep?.id === step.id}
                  isExecuting={telemetry.macro_step_index === idx && telemetry.macro_running}
                  isDragging={dragActiveId === step.id}
                  isExpanded={
                    (step.type === "group" || step.type === "mouse_path") &&
                    expandedIds.has(step.id)
                  }
                  isEditingDelay={editingDelayStepId === step.id}
                  visibleChildrenCount={
                    visibleChildrenMap.get(step.id) ?? MAX_INLINE_GROUP_CHILDREN
                  }
                  expandedIds={expandedIds}
                  visiblePointsMap={visiblePointsMap}
                  strings={strings}
                  registerWrapRef={registerWrapRef}
                  registerRowElRef={registerRowElRef}
                  onSelect={setSelectedStepId}
                  onToggleMute={handleToggleMute}
                  onBeginDrag={beginPointerDrag}
                  onToggleExpand={toggleExpand}
                  onAdjustRepeat={handleAdjustRepeat}
                  onStartEditDelay={handleStartEditDelay}
                  onEndEditDelay={handleEndEditDelay}
                  onChangeDelay={handleChangeDelay}
                  onDecompose={decomposeStepAt}
                  onMove={moveStep}
                  onDuplicate={duplicateStep}
                  onDelete={deleteStep}
                  onUpdateGroupChildMute={handleUpdateGroupChildMute}
                  onDeleteGroupChild={handleDeleteGroupChild}
                  onDeletePathPoint={handleDeletePathPoint}
                  onShowMoreChildren={handleShowMoreChildren}
                  onShowMorePoints={handleShowMorePoints}
                />
              ))
            )}
          </div>

          <div
            style={{
              height: 32,
              borderTop: "1px solid var(--border-subtle)",
              padding: "0 10px",
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
              fontSize: 11,
              color: "var(--text-muted)",
              flexShrink: 0,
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
                type="text"
                inputMode="numeric"
                className="macro-gap-input"
                style={{ width: 54, height: 22 }}
                aria-label={strings.defaultGap}
                value={String(activeMacro.default_gap_ms)}
                onChange={(e) => {
                  const n = parseNumericText(e.target.value, 60_000);
                  if (n !== null) {
                    updateActiveMacroDebounced((m) => ({ ...m, default_gap_ms: n }));
                  }
                }}
              />
              <button
                type="button"
                className="btn btn-sm"
                style={{ height: 22, padding: "0 8px", fontSize: 10.5 }}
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
                  width={122}
                  value={selectedStep.ms}
                  onChange={(ms) => updateStep({ ...selectedStep, ms }, true)}
                />
              </div>
            ) : selectedStep.type === "mouse_click" ? (
              <>
                <div className="row">
                  <span className="section-hint">{strings.targetButton}</span>
                  <MonoSelect
                    compact
                    align="right"
                    minWidth={116}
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
                    minWidth={116}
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
                  <>
                    <div className="row" style={{ gap: 6 }}>
                      <MonoStepper
                        ariaLabel="Step fixed X"
                        unit="X"
                        min={-10000}
                        max={20000}
                        step={10}
                        width={116}
                        value={selectedStep.x}
                        onChange={(x) => updateStep({ ...selectedStep, x }, true)}
                      />
                      <MonoStepper
                        ariaLabel="Step fixed Y"
                        unit="Y"
                        min={-10000}
                        max={20000}
                        step={10}
                        width={116}
                        value={selectedStep.y}
                        onChange={(y) => updateStep({ ...selectedStep, y }, true)}
                      />
                    </div>
                    <div className="row" style={{ justifyContent: "flex-end" }}>
                      <MonoTooltip text={strings.tipPick}>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => onStartPickStepPoint(selectedStep.id)}
                        >
                          <Crosshair size={12} strokeWidth={1.75} />
                          <span>{strings.pickPoint}</span>
                        </button>
                      </MonoTooltip>
                    </div>
                  </>
                )}
                <div className="row">
                  <span className="section-hint">{strings.repeat}</span>
                  <MonoStepper
                    ariaLabel="Step repeat"
                    min={1}
                    max={999}
                    unit="X"
                    width={116}
                    value={selectedStep.repeat}
                    onChange={(repeat) => updateStep({ ...selectedStep, repeat }, true)}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">Delay after</span>
                  <MonoStepper
                    ariaLabel="Step delay after ms"
                    min={0}
                    max={600000}
                    unit="MS"
                    width={116}
                    value={selectedStep.delay_after_ms}
                    onChange={(delay_after_ms) =>
                      updateStep({ ...selectedStep, delay_after_ms }, true)
                    }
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
                    width={116}
                    value={selectedStep.repeat}
                    onChange={(repeat) => updateStep({ ...selectedStep, repeat }, true)}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">{strings.dwell}</span>
                  <MonoStepper
                    ariaLabel="Macro dwell ms"
                    min={1}
                    max={5000}
                    unit="MS"
                    width={116}
                    value={selectedStep.dwell_ms}
                    onChange={(dwell_ms) => updateStep({ ...selectedStep, dwell_ms }, true)}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">Delay after</span>
                  <MonoStepper
                    ariaLabel="Step delay after ms"
                    min={0}
                    max={600000}
                    unit="MS"
                    width={116}
                    value={selectedStep.delay_after_ms}
                    onChange={(delay_after_ms) =>
                      updateStep({ ...selectedStep, delay_after_ms }, true)
                    }
                  />
                </div>
              </>
            ) : selectedStep.type === "mouse_path" ? (
              <>
                <div className="row">
                  <span className="section-hint">{strings.pathPoints}</span>
                  <span className="telemetry-sub">
                    {selectedStep.points.length} {strings.pointsLabel}
                  </span>
                </div>
                {selectedStep.points.length > 0 && (
                  <div className="row">
                    <span className="section-hint">Coords</span>
                    <span className="telemetry-sub" style={{ fontSize: 10.5 }}>
                      {selectedStep.points[0].x},{selectedStep.points[0].y} -&gt;{" "}
                      {selectedStep.points[selectedStep.points.length - 1].x},
                      {selectedStep.points[selectedStep.points.length - 1].y}
                    </span>
                  </div>
                )}
                <div className="row">
                  <span className="section-hint">{strings.pathDuration}</span>
                  <span className="telemetry-sub">
                    {selectedStep.points.reduce((s, p) => s + p.dt_ms, 0)} ms
                  </span>
                </div>
                <div className="row">
                  <span className="section-hint">Delay after</span>
                  <MonoStepper
                    ariaLabel="Step delay after ms"
                    min={0}
                    max={600000}
                    unit="MS"
                    width={116}
                    value={selectedStep.delay_after_ms}
                    onChange={(delay_after_ms) =>
                      updateStep({ ...selectedStep, delay_after_ms }, true)
                    }
                  />
                </div>
                <div className="row" style={{ justifyContent: "flex-end" }}>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      const idx = activeMacro.steps.findIndex((s) => s.id === selectedStep.id);
                      if (idx >= 0) decomposeStepAt(idx);
                    }}
                  >
                    <Ungroup size={12} strokeWidth={1.75} />
                    <span>{strings.unpackBlock}</span>
                  </button>
                </div>
              </>
            ) : selectedStep.type === "group" ? (
              <>
                <div className="row">
                  <span className="section-hint">{strings.blockName}</span>
                  <input
                    type="text"
                    className="input"
                    style={{ width: 132, height: 25, fontSize: 11.5 }}
                    aria-label={strings.blockName}
                    value={blockNameDraft}
                    onChange={(e) => setBlockNameDraft(e.target.value)}
                    onBlur={() => {
                      const trimmed = blockNameDraft.trim();
                      if (trimmed && trimmed !== selectedStep.name) {
                        updateStep({ ...selectedStep, name: trimmed });
                      } else {
                        setBlockNameDraft(selectedStep.name);
                      }
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.currentTarget.blur();
                      }
                    }}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">{strings.blockStepsLabel}</span>
                  <span className="telemetry-sub">
                    {selectedStep.steps.length} {strings.blockStepsLabel}
                  </span>
                </div>
                <div className="row">
                  <span className="section-hint">{strings.pathDuration}</span>
                  <span className="telemetry-sub">
                    {computeStepDurationMs(selectedStep)} ms
                  </span>
                </div>
                <div className="row">
                  <span className="section-hint">{strings.repeat}</span>
                  <MonoStepper
                    ariaLabel="Block repeat"
                    min={1}
                    max={999}
                    unit="X"
                    width={116}
                    value={selectedStep.repeat}
                    onChange={(repeat) => updateStep({ ...selectedStep, repeat }, true)}
                  />
                </div>
                <div className="row">
                  <span className="section-hint">Delay after</span>
                  <MonoStepper
                    ariaLabel="Step delay after ms"
                    min={0}
                    max={600000}
                    unit="MS"
                    width={116}
                    value={selectedStep.delay_after_ms}
                    onChange={(delay_after_ms) =>
                      updateStep({ ...selectedStep, delay_after_ms }, true)
                    }
                  />
                </div>
                <div className="row" style={{ justifyContent: "flex-end" }}>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      const idx = activeMacro.steps.findIndex((s) => s.id === selectedStep.id);
                      if (idx >= 0) decomposeStepAt(idx);
                    }}
                  >
                    <Ungroup size={12} strokeWidth={1.75} />
                    <span>{strings.unpackBlock}</span>
                  </button>
                </div>
              </>
            ) : selectedStep.type === "mouse_move" ? (
              <>
                <div className="row" style={{ gap: 6 }}>
                  <MonoStepper
                    ariaLabel="Move X"
                    unit="X"
                    min={-10000}
                    max={20000}
                    step={10}
                    width={116}
                    value={selectedStep.x}
                    onChange={(x) => updateStep({ ...selectedStep, x }, true)}
                  />
                  <MonoStepper
                    ariaLabel="Move Y"
                    unit="Y"
                    min={-10000}
                    max={20000}
                    step={10}
                    width={116}
                    value={selectedStep.y}
                    onChange={(y) => updateStep({ ...selectedStep, y }, true)}
                  />
                </div>
                <div className="row" style={{ justifyContent: "flex-end" }}>
                  <MonoTooltip text={strings.tipPick}>
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => onStartPickStepPoint(selectedStep.id)}
                    >
                      <Crosshair size={12} strokeWidth={1.75} />
                      <span>{strings.pickPoint}</span>
                    </button>
                  </MonoTooltip>
                </div>
                <div className="row">
                  <span className="section-hint">Delay after</span>
                  <MonoStepper
                    ariaLabel="Step delay after ms"
                    min={0}
                    max={600000}
                    unit="MS"
                    width={116}
                    value={selectedStep.delay_after_ms}
                    onChange={(delay_after_ms) =>
                      updateStep({ ...selectedStep, delay_after_ms }, true)
                    }
                  />
                </div>
              </>
            ) : selectedStep.type === "key_down" || selectedStep.type === "key_up" ? (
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
                  <span className="section-hint">Delay after</span>
                  <MonoStepper
                    ariaLabel="Step delay after ms"
                    min={0}
                    max={600000}
                    unit="MS"
                    width={116}
                    value={selectedStep.delay_after_ms}
                    onChange={(delay_after_ms) =>
                      updateStep({ ...selectedStep, delay_after_ms }, true)
                    }
                  />
                </div>
              </>
            ) : (
              <div className="section-hint">{stepSummary(selectedStep, strings).sub}</div>
            )}
          </div>

          <div className="section-block">
            <h2 className="section-title">{strings.playback}</h2>

            <div className="row">
              <span className="section-hint">{strings.replayTarget}</span>
              <div className="segmented">
                {(["direct", "background_window"] as MacroReplayTarget[]).map((rt) => (
                  <button
                    key={rt}
                    type="button"
                    className="seg-btn"
                    data-active={activeMacro.replay_target === rt}
                    onClick={() => updateActiveMacro((m) => ({ ...m, replay_target: rt }))}
                  >
                    {rt === "direct" ? strings.replayDirect : strings.replayWindow}
                  </button>
                ))}
              </div>
            </div>

            {activeMacro.replay_target === "background_window" && (
              <div className="row" style={{ gap: 6 }}>
                <MonoSelect
                  compact
                  minWidth={176}
                  maxWidth={210}
                  ariaLabel={strings.selectGameWindow}
                  placeholder={activeMacro.captured_window_label ?? strings.noWindowCaptured}
                  value={
                    activeMacro.captured_window_hwnd &&
                    windows.some((w) => w.hwnd === activeMacro.captured_window_hwnd)
                      ? String(activeMacro.captured_window_hwnd)
                      : ""
                  }
                  options={windowOptions}
                  onChange={(val) => {
                    const hwnd = val ? Number(val) : null;
                    const win = hwnd ? windows.find((w) => w.hwnd === hwnd) : undefined;
                    updateActiveMacro((m) => ({
                      ...m,
                      captured_window_hwnd: hwnd,
                      captured_window_label: win
                        ? win.process_name || win.title
                        : m.captured_window_label,
                    }));
                  }}
                />
                <button
                  type="button"
                  className="icon-btn"
                  style={{ width: 25, height: 25 }}
                  aria-label={strings.refresh}
                  onClick={onRefreshWindows}
                >
                  <RefreshCw size={11} strokeWidth={1.75} />
                </button>
              </div>
            )}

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
                  width={116}
                  value={activeMacro.repeat_mode.value}
                  onChange={(value) =>
                    updateActiveMacroDebounced((m) => ({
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
                width={96}
                disabled={!activeMacro.jitter_enabled}
                value={activeMacro.jitter_ms}
                onChange={(jitter_ms) => updateActiveMacroDebounced((m) => ({ ...m, jitter_ms }))}
              />
            </div>

            <div className="row">
              <span className="section-hint">{strings.playHotkey}</span>
              <button type="button" className="keycap-pill" onClick={onStartCapturePlayHotkey}>
                {config.play_hotkey?.label ?? "--"}
              </button>
            </div>
            <div className="row">
              <span className="section-hint">{strings.recordHotkey}</span>
              <button type="button" className="keycap-pill" onClick={onStartCaptureRecordHotkey}>
                {stopKeyLabel}
              </button>
            </div>
          </div>
        </aside>
      </div>
    </div>
  );
});
