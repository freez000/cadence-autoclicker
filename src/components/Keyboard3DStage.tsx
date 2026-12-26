import { memo, type CSSProperties, useMemo } from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  CornerDownLeft,
  Delete,
  Menu,
} from "lucide-react";

import { useKeyIsPressed } from "../lib/inputVisualStore";
import {
  FULL_MAIN_ROWS,
  FULL_NAV_KEYS,
  FULL_NUMPAD_KEYS,
  type KeycapDef,
} from "../lib/keyboardLayout";
import type { AnimPreset } from "../types/cadence";

interface Keyboard3DStageProps {
  selectedVk: number;
  pressedVk?: number | null;
  pressedVks?: readonly number[];
  animPreset: AnimPreset;
  animIntensity: number;
  animSpeed: number;
  onSelectKey: (vk: number, label: string) => void;
}

const FULL_MAIN_ITEMS = FULL_MAIN_ROWS.flat();

function buildKeyStyle(k: KeycapDef): CSSProperties | undefined {
  if (!k.units && !k.gridCol && !k.gridRow) return undefined;
  const style: CSSProperties = {};
  if (k.units) style.gridColumn = `span ${k.units}`;
  if (k.gridCol) style.gridColumn = k.gridCol;
  if (k.gridRow) style.gridRow = k.gridRow;
  return style;
}

const KEY_STYLE_MAP = new Map<string, CSSProperties | undefined>();
for (const item of FULL_MAIN_ITEMS) {
  if (!("spacer" in item)) KEY_STYLE_MAP.set(item.id, buildKeyStyle(item));
}
for (const k of FULL_NAV_KEYS) {
  KEY_STYLE_MAP.set(k.id, buildKeyStyle(k));
}
for (const k of FULL_NUMPAD_KEYS) {
  KEY_STYLE_MAP.set(k.id, buildKeyStyle(k));
}

function renderLegend(k: KeycapDef) {
  switch (k.icon) {
    case "enter":
      return <CornerDownLeft size={10} strokeWidth={1.75} />;
    case "backspace":
      return <Delete size={10} strokeWidth={1.75} />;
    case "menu":
      return <Menu size={9} strokeWidth={1.75} />;
    case "up":
      return <ArrowUp size={9} strokeWidth={2} />;
    case "down":
      return <ArrowDown size={9} strokeWidth={2} />;
    case "left":
      return <ArrowLeft size={9} strokeWidth={2} />;
    case "right":
      return <ArrowRight size={9} strokeWidth={2} />;
    default:
      return (
        <span className="key-legend-stack">
          {k.subLabel && <span className="key-sub-legend">{k.subLabel}</span>}
          <span>{k.label}</span>
        </span>
      );
  }
}

const KeycapButton = memo(function KeycapButton({
  k,
  isSelected,
  pressedProp,
  onSelectKey,
}: {
  k: KeycapDef;
  isSelected: boolean;
  pressedProp: boolean;
  onSelectKey: (vk: number, label: string) => void;
}) {
  const livePressed = useKeyIsPressed(k.vk);
  const isPressed = pressedProp || livePressed;
  const legend = useMemo(() => renderLegend(k), [k]);

  return (
    <button
      type="button"
      className={`key-well ${k.isFRow ? "key-well--frow" : ""} ${k.isMod ? "key-well--mod" : ""}`}
      style={KEY_STYLE_MAP.get(k.id)}
      data-selected={isSelected}
      data-pressed={isPressed}
      aria-label={k.ariaLabel}
      aria-pressed={isSelected}
      onClick={() => onSelectKey(k.vk, k.ariaLabel)}
    >
      <span className="key-skirt" aria-hidden="true" />
      <span className="key-face">
        <span className="key-legend">{legend}</span>
        {isSelected && <span className="key-led" aria-hidden="true" />}
      </span>
    </button>
  );
});

export const Keyboard3DStage = memo(function Keyboard3DStage({
  selectedVk,
  pressedVk = null,
  pressedVks,
  animPreset,
  animIntensity,
  animSpeed,
  onSelectKey,
}: Keyboard3DStageProps) {
  const stageStyle = useMemo(
    () =>
      ({
        "--anim-intensity": String(animIntensity),
        "--anim-speed": String(animSpeed),
      }) as CSSProperties,
    [animIntensity, animSpeed]
  );

  const isPressedProp = (vk: number) =>
    pressedVk === vk || Boolean(pressedVks?.includes(vk));

  return (
    <div className="stage-3d" data-anim-preset={animPreset} style={stageStyle}>
      <div className="kbd-chassis-full" role="group" aria-label="3D Mechanical Keyboard">
        {/* Main 60-track ANSI Block */}
        <div className="kbd-block kbd-block--main">
          {FULL_MAIN_ITEMS.map((item) =>
            "spacer" in item ? (
              <span
                key={item.id}
                aria-hidden="true"
                style={{ gridColumn: `span ${item.units ?? 1}` }}
              />
            ) : (
              <KeycapButton
                key={item.id}
                k={item}
                isSelected={selectedVk === item.vk && item.id !== "np-ent"}
                pressedProp={isPressedProp(item.vk)}
                onSelectKey={onSelectKey}
              />
            )
          )}
        </div>

        {/* Nav + Inverted-T Arrow Block */}
        <div className="kbd-block kbd-block--nav">
          {FULL_NAV_KEYS.map((k) => (
            <KeycapButton
              key={k.id}
              k={k}
              isSelected={selectedVk === k.vk && k.id !== "np-ent"}
              pressedProp={isPressedProp(k.vk)}
              onSelectKey={onSelectKey}
            />
          ))}
        </div>

        {/* Full Numpad Block */}
        <div className="kbd-block kbd-block--numpad">
          <div className="kbd-status-leds" aria-hidden="true">
            <span className="kbd-led-pip" />
            <span className="kbd-led-pip" />
            <span className="kbd-led-pip" />
          </div>
          {FULL_NUMPAD_KEYS.map((k) => (
            <KeycapButton
              key={k.id}
              k={k}
              isSelected={selectedVk === k.vk && k.id !== "np-ent"}
              pressedProp={isPressedProp(k.vk)}
              onSelectKey={onSelectKey}
            />
          ))}
        </div>
      </div>
    </div>
  );
});
