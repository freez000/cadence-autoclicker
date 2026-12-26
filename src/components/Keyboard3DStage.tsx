import { memo, type CSSProperties } from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  CornerDownLeft,
  Delete,
  Menu,
} from "lucide-react";

import { useKeyboardVisualState } from "../lib/inputVisualStore";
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

function KeycapButton({
  k,
  selectedVk,
  pressedVk,
  pressedVks,
  onSelectKey,
}: {
  k: KeycapDef;
  selectedVk: number;
  pressedVk: number | null;
  pressedVks?: readonly number[];
  onSelectKey: (vk: number, label: string) => void;
}) {
  const isSelected = selectedVk === k.vk && k.id !== "np-ent";
  const isPressed = pressedVk === k.vk || Boolean(pressedVks?.includes(k.vk));
  const style: CSSProperties = {};
  if (k.units) style.gridColumn = `span ${k.units}`;
  if (k.gridCol) style.gridColumn = k.gridCol;
  if (k.gridRow) style.gridRow = k.gridRow;

  return (
    <button
      type="button"
      className={`key-well ${k.isFRow ? "key-well--frow" : ""} ${k.isMod ? "key-well--mod" : ""}`}
      style={style}
      data-selected={isSelected}
      data-pressed={isPressed}
      aria-label={k.ariaLabel}
      aria-pressed={isSelected}
      onClick={() => onSelectKey(k.vk, k.ariaLabel)}
    >
      <span className="key-skirt" aria-hidden="true" />
      <span className="key-face">
        <span className="key-crown">
          <span className="key-legend">{renderLegend(k)}</span>
          {isSelected && <span className="key-led" aria-hidden="true" />}
        </span>
      </span>
    </button>
  );
}

export const Keyboard3DStage = memo(function Keyboard3DStage({
  selectedVk,
  pressedVk = null,
  pressedVks,
  animPreset,
  animIntensity,
  animSpeed,
  onSelectKey,
}: Keyboard3DStageProps) {
  const live = useKeyboardVisualState();
  const effectivePressedVks =
    pressedVks && pressedVks.length > 0
      ? [...live.heldVks, ...pressedVks]
      : live.heldVks;
  const effectivePressedVk = pressedVk ?? live.pulsedVk;
  const stageStyle = {
    "--anim-intensity": String(animIntensity),
    "--anim-speed": String(animSpeed),
  } as CSSProperties;

  return (
    <div className="stage-3d" data-anim-preset={animPreset} style={stageStyle}>
      <div className="kbd-chassis-full" role="group" aria-label="3D Mechanical Keyboard">
        {/* Main 60-track ANSI Block */}
        <div className="kbd-block kbd-block--main">
          {FULL_MAIN_ROWS.flat().map((item) =>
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
                selectedVk={selectedVk}
                pressedVk={effectivePressedVk}
                pressedVks={effectivePressedVks}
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
              selectedVk={selectedVk}
              pressedVk={effectivePressedVk}
              pressedVks={effectivePressedVks}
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
              selectedVk={selectedVk}
              pressedVk={effectivePressedVk}
              pressedVks={effectivePressedVks}
              onSelectKey={onSelectKey}
            />
          ))}
        </div>
      </div>
    </div>
  );
});
