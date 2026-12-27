import type { MacroStep } from "../types/cadence";

export const MAX_BLOCK_DEPTH = 4;

export interface StepLocation {
  parentId: string | null;
  index: number;
  depth: number;
  step: MacroStep;
}

export interface DropTarget {
  parentId: string | null;
  index: number;
}

export function findStepById(steps: MacroStep[], id: string): MacroStep | null {
  for (const step of steps) {
    if (step.id === id) return step;
    if (step.type === "group") {
      const found = findStepById(step.steps, id);
      if (found) return found;
    }
  }
  return null;
}

export function findStepLocation(
  steps: MacroStep[],
  id: string,
  parentId: string | null = null,
  depth = 0
): StepLocation | null {
  for (let i = 0; i < steps.length; i++) {
    const step = steps[i];
    if (step.id === id) {
      return { parentId, index: i, depth, step };
    }
    if (step.type === "group") {
      const nested = findStepLocation(step.steps, id, step.id, depth + 1);
      if (nested) return nested;
    }
  }
  return null;
}

export function containsStepId(step: MacroStep, targetId: string): boolean {
  if (step.id === targetId) return true;
  if (step.type === "group") {
    return step.steps.some((child) => containsStepId(child, targetId));
  }
  return false;
}

/**
 * Returns the height of a step subtree in block nesting levels:
 * - leaf step = 0
 * - empty group = 1
 * - group with children = 1 + max(child height)
 */
export function getSubtreeHeight(step: MacroStep): number {
  if (step.type !== "group") return 0;
  if (step.steps.length === 0) return 1;
  let maxChild = 0;
  for (const child of step.steps) {
    const h = getSubtreeHeight(child);
    if (h > maxChild) maxChild = h;
  }
  return 1 + maxChild;
}

/**
 * Validates whether `draggedId` can be dropped as a direct child of `targetParentId`
 * (or at root when `targetParentId === null`).
 * Prevents cycles (dropping a block into itself or its descendant) and enforces MAX_BLOCK_DEPTH.
 */
export function canDropStep(
  steps: MacroStep[],
  draggedId: string,
  targetParentId: string | null
): boolean {
  const draggedLoc = findStepLocation(steps, draggedId);
  if (!draggedLoc) return false;
  if (targetParentId === null) return true;

  if (containsStepId(draggedLoc.step, targetParentId)) {
    return false;
  }
  const parentLoc = findStepLocation(steps, targetParentId);
  if (!parentLoc || parentLoc.step.type !== "group") {
    return false;
  }
  const targetDepth = parentLoc.depth + 1;
  const draggedHeight = getSubtreeHeight(draggedLoc.step);
  return targetDepth + draggedHeight <= MAX_BLOCK_DEPTH;
}

export function updateStepInTree(
  steps: MacroStep[],
  id: string,
  updater: (step: MacroStep) => MacroStep
): MacroStep[] {
  let changed = false;
  const next = steps.map((step) => {
    if (step.id === id) {
      changed = true;
      return updater(step);
    }
    if (step.type === "group") {
      const updatedChildren = updateStepInTree(step.steps, id, updater);
      if (updatedChildren !== step.steps) {
        changed = true;
        return { ...step, steps: updatedChildren };
      }
    }
    return step;
  });
  return changed ? next : steps;
}

/**
 * Removes a step by ID from anywhere in the tree.
 * Empty group blocks are preserved intentionally so users can drag or add steps into them.
 */
export function deleteStepInTree(steps: MacroStep[], id: string): MacroStep[] {
  let changed = false;
  const out: MacroStep[] = [];
  for (const step of steps) {
    if (step.id === id) {
      changed = true;
      continue;
    }
    if (step.type === "group") {
      const nextChildren = deleteStepInTree(step.steps, id);
      if (nextChildren !== step.steps) {
        changed = true;
        out.push({ ...step, steps: nextChildren });
      } else {
        out.push(step);
      }
    } else {
      out.push(step);
    }
  }
  return changed ? out : steps;
}

export function insertStepInTree(
  steps: MacroStep[],
  parentId: string | null,
  newStep: MacroStep,
  index?: number
): MacroStep[] {
  if (parentId === null) {
    const out = steps.slice();
    const pos =
      index === undefined ? out.length : Math.max(0, Math.min(index, out.length));
    out.splice(pos, 0, newStep);
    return out;
  }
  let changed = false;
  const next = steps.map((step) => {
    if (step.id === parentId && step.type === "group") {
      changed = true;
      const children = step.steps.slice();
      const pos =
        index === undefined
          ? children.length
          : Math.max(0, Math.min(index, children.length));
      children.splice(pos, 0, newStep);
      return { ...step, steps: children };
    }
    if (step.type === "group") {
      const updated = insertStepInTree(step.steps, parentId, newStep, index);
      if (updated !== step.steps) {
        changed = true;
        return { ...step, steps: updated };
      }
    }
    return step;
  });
  return changed ? next : steps;
}

export function moveStepInTree(
  steps: MacroStep[],
  draggedId: string,
  target: DropTarget
): MacroStep[] {
  if (!canDropStep(steps, draggedId, target.parentId)) {
    return steps;
  }
  const srcLoc = findStepLocation(steps, draggedId);
  if (!srcLoc) return steps;

  let insertIndex = target.index;
  if (srcLoc.parentId === target.parentId) {
    if (insertIndex > srcLoc.index) {
      insertIndex -= 1;
    }
    if (insertIndex === srcLoc.index) {
      return steps;
    }
  }

  const withoutSrc = deleteStepInTree(steps, draggedId);
  return insertStepInTree(withoutSrc, target.parentId, srcLoc.step, insertIndex);
}

export function applyGapInTree(steps: MacroStep[], gapMs: number): MacroStep[] {
  return steps.map((s) => {
    if (s.type === "delay") {
      return { ...s, ms: Math.max(1, gapMs) };
    }
    if (s.type === "group") {
      return {
        ...s,
        delay_after_ms: gapMs,
        steps: applyGapInTree(s.steps, gapMs),
      };
    }
    return { ...s, delay_after_ms: gapMs };
  });
}

export function collectGroupIds(steps: MacroStep[], out: string[] = []): string[] {
  for (const s of steps) {
    if (s.type === "group") {
      out.push(s.id);
      collectGroupIds(s.steps, out);
    } else if (s.type === "mouse_path") {
      out.push(s.id);
    }
  }
  return out;
}

export function collectGroupNamesLower(
  steps: MacroStep[],
  out: Set<string> = new Set()
): Set<string> {
  for (const s of steps) {
    if (s.type === "group") {
      out.add(s.name.trim().toLowerCase());
      collectGroupNamesLower(s.steps, out);
    }
  }
  return out;
}

export function nextRecordingBlockName(steps: MacroStep[], prefix: string): string {
  const base = prefix.trim() || "Recording";
  const existing = collectGroupNamesLower(steps);
  let n = 1;
  while (existing.has(`${base} ${n}`.toLowerCase())) {
    n += 1;
  }
  return `${base} ${n}`;
}
