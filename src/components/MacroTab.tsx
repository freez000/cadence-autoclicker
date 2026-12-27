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
  ChevronsDownUp,
  ChevronsUpDown,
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
import {
  MAX_BLOCK_DEPTH,
  type DropTarget,
  applyGapInTree,
  canDropStep,
  collectGroupIds,
  deleteStepInTree,
  findStepById,
  findStepLocation,
  getSubtreeHeight,
  insertStepInTree,
  moveStepInTree,
  nextRecordingBlockName,
  updateStepInTree,
} from "../lib/macroTree";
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
  onStartRecordSession: (
    options: MacroRecordSessionOptions
  ) => Promise<TelemetrySnapshot | void> | void;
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

interface MacroNodeRowProps {
  step: MacroStep;
  idx: number;
  parentId: string | null;
  depth: number;
  indexPath: string;
  selectedStepId: string | null;
  executingTopIdx: number | null;
  macroRunning: boolean;
  dragActiveId: string | null;
  editingDelayStepId: string | null;
  renamingBlockId: string | null;
  expandedIds: Set<string>;
  visibleChildrenMap: ReadonlyMap<string, number>;
  visiblePointsMap: ReadonlyMap<string, number>;
  strings: I18nStrings;
  onSelect: (stepId: string) => void;
  onToggleMute: (stepId: string) => void;
  onBeginDrag: (stepId: string, e: React.PointerEvent) => void;
  onToggleExpand: (id: string) => void;
  onAdjustRepeat: (stepId: string, delta: number) => void;
  onStartEditDelay: (stepId: string) => void;
  onEndEditDelay: () => void;
  onChangeDelay: (stepId: string, ms: number) => void;
  onStartRenameBlock: (blockId: string) => void;
  onCommitRenameBlock: (blockId: string, nextName: string) => void;
  onCancelRenameBlock: () => void;
  onAddInsideBlock: (blockId: string) => void;
  onDecompose: (stepId: string) => void;
  onMove: (stepId: string, delta: number) => void;
  onDuplicate: (stepId: string) => void;
  onDelete: (stepId: string) => void;
  onDeletePathPoint: (ownerStepId: string, pointIdx: number) => void;
  onShowMoreChildren: (groupId: string) => void;
  onShowMorePoints: (pathId: string) => void;
}

const MacroNodeRow = memo(function MacroNodeRow({
  step,
  idx,
  parentId,
  depth,
  indexPath,
  selectedStepId,
  executingTopIdx,
  macroRunning,
  dragActiveId,
  editingDelayStepId,
  renamingBlockId,
  expandedIds,
  visibleChildrenMap,
  visiblePointsMap,
  strings,
  onSelect,
  onToggleMute,
  onBeginDrag,
  onToggleExpand,
  onAdjustRepeat,
  onStartEditDelay,
  onEndEditDelay,
  onChangeDelay,
  onStartRenameBlock,
  onCommitRenameBlock,
  onCancelRenameBlock,
  onAddInsideBlock,
  onDecompose,
  onMove,
  onDuplicate,
  onDelete,
  onDeletePathPoint,
  onShowMoreChildren,
  onShowMorePoints,
}: MacroNodeRowProps) {
  const info = useMemo(() => stepSummary(step, strings), [step, strings]);
  const rep = getRepeat(step);
  const hasRepeat =
    step.type === "key_tap" || step.type === "mouse_click" || step.type === "group";
  const afterMs = getDelayAfter(step);
  const isExpandable = step.type === "group" || step.type === "mouse_path";
  const isExpanded = isExpandable && expandedIds.has(step.id);
  const isSelected = selectedStepId === step.id;
  const isExecuting = depth === 0 && macroRunning && executingTopIdx === idx;
  const isDragging = dragActiveId === step.id;
  const isEditingDelay = editingDelayStepId === step.id;
  const isRenamingThis = step.type === "group" && renamingBlockId === step.id;
  const visibleChildrenCount = visibleChildrenMap.get(step.id) ?? MAX_INLINE_GROUP_CHILDREN;

  const [inlineName, setInlineName] = useState(step.type === "group" ? step.name : "");
  useEffect(() => {
    if (isRenamingThis && step.type === "group") {
      setInlineName(step.name);
    }
  }, [isRenamingThis, step]);

  const dragAriaLabel = depth === 0 ? `Drag step ${idx + 1}` : `Drag step ${indexPath}`;
  const isTopLevel = depth === 0;
  const indentPx = depth > 0 ? Math.min(depth, MAX_BLOCK_DEPTH) * 20 : 0;

  return (
    <div className="macro-row-wrap">
      <div
        className="macro-row"
        data-node-id={step.id}
        data-parent-id={parentId ?? ""}
        data-node-index={idx}
        data-depth={depth}
        data-is-group={step.type === "group"}
        data-is-expanded={isExpanded}
        data-child-count={step.type === "group" ? step.steps.length : 0}
        data-selected={isSelected}
        data-executing={isExecuting}
        data-muted={!step.enabled}
        data-dragging={isDragging}
        data-block={step.type === "group"}
        style={indentPx > 0 ? { paddingLeft: 10 + indentPx } : undefined}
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
          aria-label={dragAriaLabel}
          style={{ fontSize: 10, opacity: 0.65, justifyContent: "center" }}
          onPointerDown={(e) => onBeginDrag(step.id, e)}
          onClick={(e) => e.stopPropagation()}
        >
          <GripVertical size={11} strokeWidth={1.75} />
          {indexPath}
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
          {isRenamingThis ? (
            <input
              type="text"
              autoFocus
              className="input"
              style={{ height: 21, width: 130, fontSize: 11 }}
              aria-label={strings.blockName}
              value={inlineName}
              onClick={(e) => e.stopPropagation()}
              onChange={(e) => setInlineName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  onCommitRenameBlock(step.id, inlineName);
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  onCancelRenameBlock();
                }
              }}
              onBlur={() => onCommitRenameBlock(step.id, inlineName)}
            />
          ) : (
            <span
              style={{
                fontWeight: step.type === "group" ? 600 : 500,
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
              onDoubleClick={(e) => {
                if (step.type === "group") {
                  e.stopPropagation();
                  onStartRenameBlock(step.id);
                }
              }}
            >
              {info.title}
            </span>
          )}
          {info.sub && !isRenamingThis && (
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
                aria-label={
                  isTopLevel
                    ? `Decrease repeat step ${idx + 1}`
                    : `Decrease repeat step ${indexPath}`
                }
                onClick={() => onAdjustRepeat(step.id, -1)}
              >
                <Minus size={9} strokeWidth={2} />
              </button>
              <span
                className="tabular"
                data-testid={isTopLevel ? `step-repeat-${idx}` : `step-repeat-${indexPath}`}
              >
                x{rep}
              </span>
              <button
                type="button"
                className="macro-rep-btn"
                aria-label={
                  isTopLevel
                    ? `Increase repeat step ${idx + 1}`
                    : `Increase repeat step ${indexPath}`
                }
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
                aria-label={
                  isTopLevel ? `Delay after step ${idx + 1}` : `Delay after step ${indexPath}`
                }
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
                aria-label={
                  isTopLevel ? `Delay after step ${idx + 1}` : `Delay after step ${indexPath}`
                }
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
          {step.type === "group" && depth < MAX_BLOCK_DEPTH && (
            <button
              type="button"
              className="icon-btn"
              style={{ width: 20, height: 20 }}
              onClick={() => onAddInsideBlock(step.id)}
              aria-label={strings.addInsideBlock}
              title={strings.addInsideBlock}
            >
              <Plus size={11} strokeWidth={1.75} />
            </button>
          )}
          {isExpandable && (
            <button
              type="button"
              className="icon-btn"
              style={{ width: 20, height: 20 }}
              onClick={() => onDecompose(step.id)}
              aria-label={strings.unpackBlock}
              title={strings.unpackBlock}
            >
              <Ungroup size={11} strokeWidth={1.75} />
            </button>
          )}
          <button
            type="button"
            className="icon-btn"
            style={{ width: 20, height: 20 }}
            onClick={() => onMove(step.id, -1)}
            aria-label="Move up"
          >
            <ArrowUp size={11} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="icon-btn"
            style={{ width: 20, height: 20 }}
            onClick={() => onMove(step.id, 1)}
            aria-label="Move down"
          >
            <ArrowDown size={11} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="icon-btn"
            style={{ width: 20, height: 20 }}
            onClick={() => onDuplicate(step.id)}
            aria-label={strings.duplicateStep}
          >
            <Copy size={11} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="icon-btn icon-btn--danger"
            style={{ width: 20, height: 20 }}
            onClick={() => onDelete(step.id)}
            aria-label={strings.delete}
          >
            <Trash2 size={11} strokeWidth={1.75} />
          </button>
        </span>
      </div>

      {isExpanded && step.type === "group" && (
        <div className="macro-block-children">
          {step.steps.length === 0 ? (
            <div
              className="macro-empty-block"
              style={{ paddingLeft: 28 + indentPx }}
            >
              {strings.noSteps}
            </div>
          ) : (
            step.steps.slice(0, visibleChildrenCount).map((child, ci) => (
              <MacroNodeRow
                key={child.id}
                step={child}
                idx={ci}
                parentId={step.id}
                depth={depth + 1}
                indexPath={`${indexPath}.${ci + 1}`}
                selectedStepId={selectedStepId}
                executingTopIdx={executingTopIdx}
                macroRunning={macroRunning}
                dragActiveId={dragActiveId}
                editingDelayStepId={editingDelayStepId}
                renamingBlockId={renamingBlockId}
                expandedIds={expandedIds}
                visibleChildrenMap={visibleChildrenMap}
                visiblePointsMap={visiblePointsMap}
                strings={strings}
                onSelect={onSelect}
                onToggleMute={onToggleMute}
                onBeginDrag={onBeginDrag}
                onToggleExpand={onToggleExpand}
                onAdjustRepeat={onAdjustRepeat}
                onStartEditDelay={onStartEditDelay}
                onEndEditDelay={onEndEditDelay}
                onChangeDelay={onChangeDelay}
                onStartRenameBlock={onStartRenameBlock}
                onCommitRenameBlock={onCommitRenameBlock}
                onCancelRenameBlock={onCancelRenameBlock}
                onAddInsideBlock={onAddInsideBlock}
                onDecompose={onDecompose}
                onMove={onMove}
                onDuplicate={onDuplicate}
                onDelete={onDelete}
                onDeletePathPoint={onDeletePathPoint}
                onShowMoreChildren={onShowMoreChildren}
                onShowMorePoints={onShowMorePoints}
              />
            ))
          )}
          {step.steps.length > visibleChildrenCount && (
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              style={{
                height: 22,
                fontSize: 10.5,
                alignSelf: "flex-start",
                marginLeft: 28 + indentPx,
                marginTop: 2,
              }}
              onClick={() => onShowMoreChildren(step.id)}
            >
              +{Math.min(MAX_INLINE_GROUP_CHILDREN, step.steps.length - visibleChildrenCount)} /{" "}
              {step.steps.length} {strings.blockStepsLabel}
            </button>
          )}
        </div>
      )}

      {isExpanded && step.type === "mouse_path" && (() => {
        const ptsLimit = visiblePointsMap.get(step.id) ?? MAX_INLINE_PATH_POINTS;
        return (
          <div
            className="macro-block-drawer"
            style={indentPx > 0 ? { paddingLeft: 32 + indentPx } : undefined}
          >
            {step.points.slice(0, ptsLimit).map((pt, pi) => (
              <div key={`${step.id}-p-${pi}`} className="macro-point-row">
                <span className="tabular telemetry-sub" style={{ fontSize: 10 }}>
                  {indexPath}.{pi + 1}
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
                  onClick={() => onDeletePathPoint(step.id, pi)}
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
                {strings.showAllPoints} +
                {Math.min(PATH_POINTS_PAGE, step.points.length - ptsLimit)} / {step.points.length}{" "}
                {strings.pointsLabel}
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
  const [renamingBlockId, setRenamingBlockId] = useState<string | null>(null);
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

  // Zero-re-render rAF tree-aware pointer drag-and-drop
  const [dragActiveId, setDragActiveId] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const dropLineRef = useRef<HTMLDivElement | null>(null);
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
  const selectedStep = useMemo(
    () => (selectedStepId ? findStepById(activeMacro.steps, selectedStepId) : null),
    [activeMacro.steps, selectedStepId]
  );

  // Select first step automatically on initial load / macro switch if nothing is selected,
  // while keeping deleteSafe (deleting a step clears selection instead of jumping to step 0).
  const lastMacroInitRef = useRef<string | null>(null);
  useEffect(() => {
    if (lastMacroInitRef.current !== activeMacro.id) {
      lastMacroInitRef.current = activeMacro.id;
      setSelectedStepId(activeMacro.steps[0]?.id ?? null);
    }
  }, [activeMacro.id, activeMacro.steps]);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
    };
  }, []);

  const showToast = useCallback((text: string, isError = false) => {
    setFileToast({ text, isError });
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setFileToast(null);
      toastTimerRef.current = null;
    }, 3200);
  }, []);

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
      next.set(
        groupId,
        (prev.get(groupId) ?? MAX_INLINE_GROUP_CHILDREN) + MAX_INLINE_GROUP_CHILDREN
      );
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
    setRenamingBlockId(null);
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
        (m) => ({ ...m, steps: updateStepInTree(m.steps, next.id, () => next) }),
        debounced
      );
    },
    [updateActiveMacroStable]
  );

  const deleteStep = useCallback(
    (id: string) => {
      updateActiveMacroStable((m) => ({ ...m, steps: deleteStepInTree(m.steps, id) }));
      setSelectedStepId((prev) => (prev === id ? null : prev));
      setEditingDelayStepId((prev) => (prev === id ? null : prev));
      setRenamingBlockId((prev) => (prev === id ? null : prev));
    },
    [updateActiveMacroStable]
  );

  const moveStep = useCallback(
    (stepId: string, delta: number) => {
      const steps = activeMacroRef.current.steps;
      const loc = findStepLocation(steps, stepId);
      if (!loc) return;
      const siblings =
        loc.parentId === null
          ? steps
          : (() => {
              const p = findStepById(steps, loc.parentId);
              return p && p.type === "group" ? p.steps : [];
            })();
      const targetIdx = loc.index + delta;
      if (targetIdx < 0 || targetIdx >= siblings.length) return;
      const insertAt = delta > 0 ? targetIdx + 1 : targetIdx;
      updateActiveMacroStable((m) => ({
        ...m,
        steps: moveStepInTree(m.steps, stepId, { parentId: loc.parentId, index: insertAt }),
      }));
    },
    [updateActiveMacroStable]
  );

  const duplicateStep = useCallback(
    (stepId: string) => {
      const loc = findStepLocation(activeMacroRef.current.steps, stepId);
      if (!loc) return;
      const copy = cloneStepWithNewIds(loc.step);
      updateActiveMacroStable((m) => ({
        ...m,
        steps: insertStepInTree(m.steps, loc.parentId, copy, loc.index + 1),
      }));
      setSelectedStepId(copy.id);
    },
    [updateActiveMacroStable]
  );

  const decomposeStep = useCallback(
    (stepId: string) => {
      const steps = activeMacroRef.current.steps;
      const loc = findStepLocation(steps, stepId);
      if (!loc) return;
      const target = loc.step;
      let expanded: MacroStep[] = [];
      if (target.type === "group") {
        // Respect repeat > 1 (with 35ms inter-repeat gap) and preserve trailing delay_after_ms.
        const reps = Math.max(1, Math.min(target.repeat, 100));
        for (let r = 0; r < reps; r += 1) {
          for (const c of target.steps) {
            if (expanded.length >= 500) break;
            const cloned = cloneStepWithNewIds(c);
            expanded.push(target.enabled ? cloned : { ...cloned, enabled: false });
          }
          if (r + 1 < reps && expanded.length < 500) {
            const last = expanded[expanded.length - 1];
            if (last) {
              if (last.type === "delay") {
                expanded[expanded.length - 1] = {
                  ...last,
                  ms: Math.min(600_000, last.ms + 35),
                };
              } else {
                expanded[expanded.length - 1] = {
                  ...last,
                  delay_after_ms: Math.min(600_000, last.delay_after_ms + 35),
                };
              }
            }
          }
          if (expanded.length >= 500) break;
        }
        if (target.delay_after_ms > 0) {
          if (expanded.length > 0) {
            const last = expanded[expanded.length - 1];
            if (last.type === "delay") {
              expanded[expanded.length - 1] = {
                ...last,
                ms: Math.min(600_000, last.ms + target.delay_after_ms),
              };
            } else {
              expanded[expanded.length - 1] = {
                ...last,
                delay_after_ms: Math.min(600_000, last.delay_after_ms + target.delay_after_ms),
              };
            }
          } else {
            expanded.push({
              type: "delay",
              id: makeStepId(),
              ms: Math.min(600_000, Math.max(1, target.delay_after_ms)),
              enabled: target.enabled,
            });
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
        let next = deleteStepInTree(m.steps, target.id);
        for (let i = 0; i < expanded.length; i += 1) {
          next = insertStepInTree(next, loc.parentId, expanded[i], loc.index + i);
        }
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
        steps: updateStepInTree(m.steps, stepId, (s) => ({ ...s, enabled: !s.enabled })),
      }));
    },
    [updateActiveMacroStable]
  );

  const handleAdjustRepeat = useCallback(
    (stepId: string, delta: number) => {
      updateActiveMacroStable((m) => ({
        ...m,
        steps: updateStepInTree(m.steps, stepId, (s) => setRepeat(s, getRepeat(s) + delta)),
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
          steps: updateStepInTree(m.steps, stepId, (s) => setDelayAfter(s, ms)),
        }),
        true
      );
    },
    [updateActiveMacroStable]
  );

  const handleStartRenameBlock = useCallback((blockId: string) => {
    setRenamingBlockId(blockId);
  }, []);

  const handleCommitRenameBlock = useCallback(
    (blockId: string, nextName: string) => {
      const trimmed = nextName.trim();
      if (trimmed) {
        updateActiveMacroStable((m) => ({
          ...m,
          steps: updateStepInTree(m.steps, blockId, (s) =>
            s.type === "group" ? { ...s, name: trimmed } : s
          ),
        }));
      }
      setRenamingBlockId(null);
    },
    [updateActiveMacroStable]
  );

  const handleCancelRenameBlock = useCallback(() => {
    setRenamingBlockId(null);
  }, []);

  const handleAddInsideBlock = useCallback(
    (blockId: string) => {
      const newStep: MacroStep = {
        type: "key_tap",
        id: makeStepId(),
        vk: 0x45,
        label: "E",
        dwell_ms: 25,
        extended: false,
        ctrl: false,
        alt: false,
        shift: false,
        repeat: 1,
        delay_after_ms: activeMacroRef.current.default_gap_ms,
        enabled: true,
      };
      updateActiveMacroStable((m) => ({
        ...m,
        steps: insertStepInTree(m.steps, blockId, newStep),
      }));
      setExpandedIds((prev) => new Set(prev).add(blockId));
      setSelectedStepId(newStep.id);
    },
    [updateActiveMacroStable]
  );

  const handleDeletePathPoint = useCallback(
    (ownerStepId: string, pointIdx: number) => {
      updateActiveMacroStable((m) => ({
        ...m,
        steps: updateStepInTree(m.steps, ownerStepId, (s) => {
          if (s.type !== "mouse_path") return s;
          return { ...s, points: s.points.filter((_, i) => i !== pointIdx) };
        }),
      }));
    },
    [updateActiveMacroStable]
  );

  // Zero-re-render rAF tree-aware pointer drag-and-drop
  const beginPointerDrag = useCallback(
    (stepId: string, e: React.PointerEvent) => {
      e.preventDefault();
      e.stopPropagation();
      dragCleanupRef.current?.();
      setDragActiveId(stepId);

      let lastClientY = Number.isFinite(e.clientY) ? e.clientY : 0;
      let rafId: number | null = null;
      let currentTarget: DropTarget | null = null;
      let currentHighlightEl: HTMLElement | null = null;
      let hoverExpandTimer: number | null = null;
      let hoverExpandBlockId: string | null = null;

      const clearVisuals = () => {
        if (currentHighlightEl) {
          currentHighlightEl.removeAttribute("data-drop-into");
          currentHighlightEl.removeAttribute("data-drop-invalid");
          currentHighlightEl = null;
        }
        if (dropLineRef.current) {
          dropLineRef.current.hidden = true;
        }
        if (hoverExpandTimer !== null) {
          window.clearTimeout(hoverExpandTimer);
          hoverExpandTimer = null;
        }
        hoverExpandBlockId = null;
      };

      const computeAndRenderTarget = (clientY: number) => {
        const listEl = listRef.current;
        if (!listEl) return null;
        const listRect = listEl.getBoundingClientRect();
        const rows = Array.from(listEl.querySelectorAll<HTMLElement>(".macro-row"));
        if (rows.length === 0) return null;

        let chosenRow: HTMLElement | null = null;
        let chosenRect: DOMRect | null = null;
        for (const rEl of rows) {
          const rect = rEl.getBoundingClientRect();
          if (clientY >= rect.top && clientY <= rect.bottom) {
            chosenRow = rEl;
            chosenRect = rect;
            break;
          }
        }
        if (!chosenRow || !chosenRect) {
          const firstRect = rows[0].getBoundingClientRect();
          const lastRect = rows[rows.length - 1].getBoundingClientRect();
          if (clientY < firstRect.top) {
            chosenRow = rows[0];
            chosenRect = firstRect;
          } else {
            chosenRow = rows[rows.length - 1];
            chosenRect = lastRect;
          }
        }

        const rowId = chosenRow.dataset.nodeId ?? "";
        const rowParentId = chosenRow.dataset.parentId ? chosenRow.dataset.parentId : null;
        const rowIndex = Number(chosenRow.dataset.nodeIndex ?? "0");
        const rowDepth = Number(chosenRow.dataset.depth ?? "0");
        const isGroup = chosenRow.dataset.isGroup === "true";
        const isExpanded = chosenRow.dataset.isExpanded === "true";
        const childCount = Number(chosenRow.dataset.childCount ?? "0");

        const relY = chosenRect.height > 0 ? (clientY - chosenRect.top) / chosenRect.height : 0.5;

        let mode: "before" | "into" | "after" = "after";
        let target: DropTarget;
        let lineDepth = rowDepth;
        let lineY = chosenRect.bottom - listRect.top + listEl.scrollTop;

        if (isGroup && relY >= 0.25 && relY <= 0.75) {
          mode = "into";
          target = { parentId: rowId, index: isExpanded ? 0 : childCount };
          lineDepth = rowDepth + 1;
        } else if (relY < (isGroup ? 0.25 : 0.5)) {
          mode = "before";
          target = { parentId: rowParentId, index: rowIndex };
          lineY = chosenRect.top - listRect.top + listEl.scrollTop;
        } else {
          mode = "after";
          if (isGroup && isExpanded && childCount > 0) {
            target = { parentId: rowId, index: 0 };
            lineDepth = rowDepth + 1;
          } else {
            target = { parentId: rowParentId, index: rowIndex + 1 };
          }
          lineY = chosenRect.bottom - listRect.top + listEl.scrollTop;
        }

        const valid = canDropStep(activeMacroRef.current.steps, stepId, target.parentId);

        if (currentHighlightEl && currentHighlightEl !== chosenRow) {
          currentHighlightEl.removeAttribute("data-drop-into");
          currentHighlightEl.removeAttribute("data-drop-invalid");
          currentHighlightEl = null;
        }

        if (mode === "into") {
          if (dropLineRef.current) dropLineRef.current.hidden = true;
          chosenRow.setAttribute(valid ? "data-drop-into" : "data-drop-invalid", "true");
          chosenRow.removeAttribute(valid ? "data-drop-invalid" : "data-drop-into");
          currentHighlightEl = chosenRow;
          if (valid && !isExpanded && hoverExpandBlockId !== rowId) {
            if (hoverExpandTimer !== null) window.clearTimeout(hoverExpandTimer);
            hoverExpandBlockId = rowId;
            hoverExpandTimer = window.setTimeout(() => {
              setExpandedIds((prev) => {
                const next = new Set(prev);
                next.add(rowId);
                return next;
              });
            }, 450);
          }
        } else {
          if (hoverExpandTimer !== null) {
            window.clearTimeout(hoverExpandTimer);
            hoverExpandTimer = null;
            hoverExpandBlockId = null;
          }
          if (dropLineRef.current) {
            if (valid) {
              dropLineRef.current.hidden = false;
              dropLineRef.current.style.transform = `translateY(${Math.max(0, Math.round(lineY))}px)`;
              dropLineRef.current.style.left = `${10 + Math.min(lineDepth, MAX_BLOCK_DEPTH) * 20}px`;
            } else {
              dropLineRef.current.hidden = true;
            }
          }
        }

        return valid ? target : null;
      };

      const stepFrame = () => {
        rafId = null;
        const listEl = listRef.current;
        let scrolling = false;
        if (listEl) {
          const rect = listEl.getBoundingClientRect();
          const prevScroll = listEl.scrollTop;
          if (lastClientY < rect.top + 36) {
            listEl.scrollTop -= 6;
            scrolling = listEl.scrollTop !== prevScroll;
          } else if (lastClientY > rect.bottom - 36) {
            listEl.scrollTop += 6;
            scrolling = listEl.scrollTop !== prevScroll;
          }
        }
        currentTarget = computeAndRenderTarget(lastClientY);
        if (scrolling && rafId === null) {
          rafId = window.requestAnimationFrame(stepFrame);
        }
      };

      const onMove = (ev: PointerEvent) => {
        if (!Number.isFinite(ev.clientY)) return;
        lastClientY = ev.clientY;
        if (rafId === null) {
          rafId = window.requestAnimationFrame(stepFrame);
        }
      };

      const cleanup = () => {
        if (rafId !== null) {
          window.cancelAnimationFrame(rafId);
          rafId = null;
        }
        clearVisuals();
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onCancel);
        window.removeEventListener("blur", onCancel);
        window.removeEventListener("keydown", onKeyDown);
        dragCleanupRef.current = null;
      };

      const onUp = () => {
        // Compute synchronously from latest pointer position so fast/synthetic drags commit cleanly.
        const finalTarget = computeAndRenderTarget(lastClientY) ?? currentTarget;
        cleanup();
        setDragActiveId(null);
        if (finalTarget) {
          updateActiveMacroStable((m) => ({
            ...m,
            steps: moveStepInTree(m.steps, stepId, finalTarget),
          }));
          if (finalTarget.parentId !== null) {
            const pid = finalTarget.parentId;
            setExpandedIds((prev) => (prev.has(pid) ? prev : new Set(prev).add(pid)));
          }
        }
      };

      const onCancel = () => {
        cleanup();
        setDragActiveId(null);
      };

      const onKeyDown = (ev: KeyboardEvent) => {
        if (ev.key === "Escape") {
          onCancel();
        }
      };

      dragCleanupRef.current = cleanup;
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onCancel);
      window.addEventListener("blur", onCancel);
      window.addEventListener("keydown", onKeyDown);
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
      steps: activeMacro.steps.map(cloneStepWithNewIds),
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

  function addEmptyBlock() {
    const block: MacroStep = {
      type: "group",
      id: makeStepId(),
      name: nextRecordingBlockName(activeMacro.steps, strings.blockLabel),
      steps: [],
      repeat: 1,
      delay_after_ms: 0,
      enabled: true,
    };
    addStep(block);
    setExpandedIds((prev) => new Set(prev).add(block.id));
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
    updateActiveMacro((m) => ({
      ...m,
      steps: applyGapInTree(m.steps, gap),
    }));
  }

  const canWrapAllSteps = useMemo(() => {
    if (activeMacro.steps.length < 2) return false;
    let maxH = 0;
    for (const s of activeMacro.steps) {
      const h = getSubtreeHeight(s);
      if (h > maxH) maxH = h;
    }
    // Wrapping puts existing steps at depth 1; deepest child must stay <= MAX_BLOCK_DEPTH.
    return 1 + maxH <= MAX_BLOCK_DEPTH;
  }, [activeMacro.steps]);

  function wrapAllStepsAsBlock() {
    if (!canWrapAllSteps) return;
    const block: MacroStep = {
      type: "group",
      id: makeStepId(),
      name: nextRecordingBlockName(activeMacro.steps, strings.blockLabel),
      steps: activeMacro.steps.map(cloneStepWithNewIds),
      repeat: 1,
      delay_after_ms: 0,
      enabled: true,
    };
    updateActiveMacro((m) => ({ ...m, steps: [block] }));
    setSelectedStepId(block.id);
    setExpandedIds((prev) => new Set(prev).add(block.id));
  }

  const allExpandableIds = useMemo(
    () => collectGroupIds(activeMacro.steps),
    [activeMacro.steps]
  );
  const allExpanded =
    allExpandableIds.length > 0 && allExpandableIds.every((id) => expandedIds.has(id));

  function toggleExpandAll() {
    if (allExpanded) {
      setExpandedIds(new Set());
    } else {
      setExpandedIds(new Set(allExpandableIds));
    }
  }

  function handleListKeyDown(e: ReactKeyboardEvent<HTMLDivElement>) {
    if (!selectedStep) return;
    if (e.target instanceof HTMLInputElement) return;

    if (e.key === "Delete") {
      e.preventDefault();
      deleteStep(selectedStep.id);
    } else if (e.ctrlKey && e.key.toLowerCase() === "d") {
      e.preventDefault();
      duplicateStep(selectedStep.id);
    } else if (e.altKey && e.key === "ArrowUp") {
      e.preventDefault();
      moveStep(selectedStep.id, -1);
    } else if (e.altKey && e.key === "ArrowDown") {
      e.preventDefault();
      moveStep(selectedStep.id, 1);
    }
  }

  function launchRecording() {
    if (recMode === "window" && !liveRecWin) {
      setRecMenuOpen(true);
      onRefreshWindows();
      return;
    }
    const targetHwnd = recMode === "window" && liveRecWin ? liveRecWin.hwnd : null;
    const targetLabel =
      recMode === "window" && liveRecWin ? liveRecWin.process_name || liveRecWin.title : null;
    setRecMenuOpen(false);
    (document.activeElement as HTMLElement | null)?.blur?.();
    const res = onStartRecordSession({
      mode: recMode,
      target_hwnd: targetHwnd,
      target_label: targetLabel,
      countdown_secs: config.record_countdown_secs,
      record_delays: config.record_delays,
      record_mouse_moves: config.record_mouse_moves,
      append: config.record_append,
      as_block: config.record_as_block,
      active_macro_id: activeMacro.id,
      block_name_prefix: strings.recordingPrefix,
    });
    if (res && typeof (res as Promise<unknown>).catch === "function") {
      void (res as Promise<unknown>).catch((err) => {
        showToast(`${strings.recordStartFailed}: ${String(err)}`, true);
      });
    }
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
  const isPlayPausedGuard =
    telemetry.macro_running &&
    (telemetry.guard === "own_app_focused" ||
      telemetry.guard === "cursor_over_gui" ||
      telemetry.guard === "fixed_point_over_gui");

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
            <div className="macro-split-rec">
              <MonoTooltip text={strings.tipRecord} placement="bottom">
                <button
                  type="button"
                  className={`btn btn-sm ${isRecBusy ? "btn-record-active" : ""}`}
                  disabled={telemetry.macro_running && !isRecBusy}
                  onClick={() => {
                    if (isRecBusy) {
                      onStopRecord();
                      return;
                    }
                    launchRecording();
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
              <button
                type="button"
                className={`btn btn-sm macro-split-chevron ${isRecBusy ? "btn-record-active" : ""}`}
                aria-label={strings.recordOptions}
                aria-expanded={recMenuOpen}
                disabled={isRecBusy || telemetry.macro_running}
                onClick={() => {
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
                <ChevronDown size={12} strokeWidth={2} />
              </button>
            </div>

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
                  <span className="section-hint">{strings.modeLabel}</span>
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
              className={`btn btn-sm ${
                isPlayPausedGuard ? "btn-play-paused" : telemetry.macro_running ? "btn-inverted" : ""
              }`}
              disabled={isRecBusy || (!telemetry.macro_running && activeMacro.steps.length === 0)}
              onClick={onTogglePlay}
            >
              {telemetry.macro_running ? (
                <Square size={12} strokeWidth={2} />
              ) : (
                <Play size={12} strokeWidth={2} />
              )}
              <span>
                {isPlayPausedGuard
                  ? strings.playPausedFocus
                  : telemetry.macro_running
                  ? strings.stop
                  : strings.play}
              </span>
            </button>
          </MonoTooltip>
          <MonoTooltip text={strings.tipClear} placement="bottom">
            <button
              type="button"
              className="btn btn-sm btn-ghost btn-danger-ghost"
              disabled={isRecBusy || telemetry.macro_running}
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
            <button type="button" className="btn btn-sm" onClick={addEmptyBlock}>
              {strings.addBlock}
            </button>
            {canWrapAllSteps && (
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
            {allExpandableIds.length > 0 && (
              <MonoTooltip
                text={allExpanded ? strings.collapseAll : strings.expandAll}
                placement="bottom"
              >
                <button
                  type="button"
                  className="icon-btn"
                  style={{ width: 25, height: 25 }}
                  aria-label={allExpanded ? strings.collapseAll : strings.expandAll}
                  onClick={toggleExpandAll}
                >
                  {allExpanded ? (
                    <ChevronsDownUp size={12} strokeWidth={1.75} />
                  ) : (
                    <ChevronsUpDown size={12} strokeWidth={1.75} />
                  )}
                </button>
              </MonoTooltip>
            )}
          </div>

          <div className="macro-list-head">
            <span />
            <span style={{ textAlign: "center" }}>#</span>
            <span />
            <span>{strings.colAction}</span>
            <span style={{ textAlign: "center" }}>{strings.colRepeat}</span>
            <span style={{ textAlign: "center" }}>{strings.colGap}</span>
            <span style={{ textAlign: "right" }}>{strings.colOrder}</span>
          </div>

          <div ref={listRef} className="macro-list">
            <div ref={dropLineRef} className="macro-drop-line" hidden />
            {activeMacro.steps.length === 0 ? (
              <div className="empty-state">
                <Clock size={22} strokeWidth={1.5} />
                <div>{strings.noSteps}</div>
              </div>
            ) : (
              activeMacro.steps.map((step, idx) => (
                <MacroNodeRow
                  key={step.id}
                  step={step}
                  idx={idx}
                  parentId={null}
                  depth={0}
                  indexPath={String(idx + 1).padStart(2, "0")}
                  selectedStepId={selectedStep?.id ?? null}
                  executingTopIdx={telemetry.macro_step_index}
                  macroRunning={telemetry.macro_running}
                  dragActiveId={dragActiveId}
                  editingDelayStepId={editingDelayStepId}
                  renamingBlockId={renamingBlockId}
                  expandedIds={expandedIds}
                  visibleChildrenMap={visibleChildrenMap}
                  visiblePointsMap={visiblePointsMap}
                  strings={strings}
                  onSelect={setSelectedStepId}
                  onToggleMute={handleToggleMute}
                  onBeginDrag={beginPointerDrag}
                  onToggleExpand={toggleExpand}
                  onAdjustRepeat={handleAdjustRepeat}
                  onStartEditDelay={handleStartEditDelay}
                  onEndEditDelay={handleEndEditDelay}
                  onChangeDelay={handleChangeDelay}
                  onStartRenameBlock={handleStartRenameBlock}
                  onCommitRenameBlock={handleCommitRenameBlock}
                  onCancelRenameBlock={handleCancelRenameBlock}
                  onAddInsideBlock={handleAddInsideBlock}
                  onDecompose={decomposeStep}
                  onMove={moveStep}
                  onDuplicate={duplicateStep}
                  onDelete={deleteStep}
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
                <span className="section-hint">{strings.durationLabel}</span>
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
                      { value: "hold" as ClickKind, label: strings.holdAction },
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
                  <span className="section-hint">{strings.delayAfterLabel}</span>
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
                  <span className="section-hint">{strings.keyLabel}</span>
                  <button
                    type="button"
                    className="keycap-pill"
                    onClick={() => onStartCaptureStepKey(selectedStep.id)}
                  >
                    {selectedStep.label}
                  </button>
                </div>
                <div className="row">
                  <span className="section-hint">{strings.modifiersLabel}</span>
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
                  <span className="section-hint">{strings.delayAfterLabel}</span>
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
                    <span className="section-hint">{strings.coordsLabel}</span>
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
                  <span className="section-hint">{strings.delayAfterLabel}</span>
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
                    onClick={() => decomposeStep(selectedStep.id)}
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
                      } else if (e.key === "Escape") {
                        setBlockNameDraft(selectedStep.name);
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
                  <span className="section-hint">{strings.delayAfterLabel}</span>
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
                    onClick={() => decomposeStep(selectedStep.id)}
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
                  <span className="section-hint">{strings.delayAfterLabel}</span>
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
                  <span className="section-hint">{strings.keyLabel}</span>
                  <button
                    type="button"
                    className="keycap-pill"
                    onClick={() => onStartCaptureStepKey(selectedStep.id)}
                  >
                    {selectedStep.label}
                  </button>
                </div>
                <div className="row">
                  <span className="section-hint">{strings.delayAfterLabel}</span>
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
                    onClick={() => {
                      updateActiveMacro((m) => ({ ...m, replay_target: rt }));
                      if (rt === "background_window") {
                        onRefreshWindows();
                      }
                    }}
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
