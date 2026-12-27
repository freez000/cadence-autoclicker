import { describe, expect, it } from "vitest";

import {
  MAX_BLOCK_DEPTH,
  applyGapInTree,
  canDropStep,
  deleteStepInTree,
  findStepById,
  findStepLocation,
  insertStepInTree,
  moveStepInTree,
  nextRecordingBlockName,
  updateStepInTree,
} from "../lib/macroTree";
import type { MacroStep } from "../types/cadence";

function key(id: string, label = "E"): MacroStep {
  return {
    type: "key_tap",
    id,
    vk: 0x45,
    label,
    dwell_ms: 25,
    extended: false,
    ctrl: false,
    alt: false,
    shift: false,
    repeat: 1,
    delay_after_ms: 0,
    enabled: true,
  };
}

function grp(id: string, name: string, steps: MacroStep[] = []): MacroStep {
  return {
    type: "group",
    id,
    name,
    steps,
    repeat: 1,
    delay_after_ms: 0,
    enabled: true,
  };
}

describe("macroTree", () => {
  it("moves top-level step into a block, reorders inside, and moves back out", () => {
    const initial: MacroStep[] = [key("a"), key("b"), grp("g1", "Block 1", [key("c")])];

    const into = moveStepInTree(initial, "a", { parentId: "g1", index: 1 });
    expect(into.map((s) => s.id)).toEqual(["b", "g1"]);
    const g1AfterInto = findStepById(into, "g1");
    expect(g1AfterInto?.type === "group" && g1AfterInto.steps.map((s) => s.id)).toEqual([
      "c",
      "a",
    ]);

    const reordered = moveStepInTree(into, "a", { parentId: "g1", index: 0 });
    const g1Reordered = findStepById(reordered, "g1");
    expect(g1Reordered?.type === "group" && g1Reordered.steps.map((s) => s.id)).toEqual([
      "a",
      "c",
    ]);

    const backOut = moveStepInTree(reordered, "c", { parentId: null, index: 0 });
    expect(backOut.map((s) => s.id)).toEqual(["c", "b", "g1"]);
  });

  it("prevents cycles and enforces MAX_BLOCK_DEPTH", () => {
    const g3 = grp("g3", "L3", [key("leaf")]);
    const g2 = grp("g2", "L2", [g3]);
    const g1 = grp("g1", "L1", [g2]);
    const g0 = grp("g0", "L0", [g1]);
    const sibling = grp("sib", "Sibling", [key("s")]);
    const tree: MacroStep[] = [g0, sibling];

    // Cycle guards
    expect(canDropStep(tree, "g0", "g0")).toBe(false);
    expect(canDropStep(tree, "g0", "g2")).toBe(false);
    expect(canDropStep(tree, "g1", "g3")).toBe(false);
    expect(moveStepInTree(tree, "g0", { parentId: "g2", index: 0 })).toBe(tree);

    // g0 has height 4 (g0 -> g1 -> g2 -> g3 -> leaf); dropping into sib (depth 0 -> targetDepth 1) exceeds MAX_BLOCK_DEPTH=4.
    expect(MAX_BLOCK_DEPTH).toBe(4);
    expect(canDropStep(tree, "g0", "sib")).toBe(false);

    // Leaf step CAN still drop inside g3 (targetDepth 4 + height 0 == 4).
    expect(canDropStep(tree, "s", "g3")).toBe(true);
    // An empty group (height 1) cannot drop into g3 (targetDepth 4 + 1 == 5 > 4).
    expect(canDropStep(tree, "sib", "g3")).toBe(false);
    // An empty group CAN drop into g2 (targetDepth 3 + 1 == 4 <= 4).
    expect(canDropStep(tree, "sib", "g2")).toBe(true);
  });

  it("preserves empty blocks when deleting the last child", () => {
    const tree: MacroStep[] = [grp("g1", "Emptyable", [key("only")])];
    const next = deleteStepInTree(tree, "only");
    expect(next.length).toBe(1);
    expect(next[0].type).toBe("group");
    if (next[0].type === "group") {
      expect(next[0].steps).toEqual([]);
    }
  });

  it("updates, inserts, finds locations, applies gaps recursively, and numbers recording blocks", () => {
    const tree: MacroStep[] = [
      grp("g1", "Recording 1", [key("c1")]),
      grp("g2", "Other", [grp("g3", "Recording 2", [])]),
    ];
    expect(findStepLocation(tree, "c1")).toMatchObject({
      parentId: "g1",
      index: 0,
      depth: 1,
    });
    const inserted = insertStepInTree(tree, "g3", key("c2"), 0);
    expect(findStepById(inserted, "c2")?.id).toBe("c2");

    const updated = updateStepInTree(inserted, "c2", (s) =>
      s.type === "key_tap" ? { ...s, label: "Q" } : s
    );
    const c2 = findStepById(updated, "c2");
    expect(c2?.type === "key_tap" && c2.label).toBe("Q");

    const gapped = applyGapInTree(updated, 120);
    const g1 = findStepById(gapped, "g1");
    expect(g1?.type === "group" && g1.delay_after_ms).toBe(120);
    const c1 = findStepById(gapped, "c1");
    expect(c1?.type === "key_tap" && c1.delay_after_ms).toBe(120);

    expect(nextRecordingBlockName(tree, "Recording")).toBe("Recording 3");
    expect(nextRecordingBlockName(tree, "Enregistrement")).toBe("Enregistrement 1");
  });
});
