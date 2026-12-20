import type { CSSProperties } from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  CornerDownLeft,
  Delete,
  Space,
} from "lucide-react";

import { KEYBOARD_75_ROWS, type KeycapDef } from "../lib/keyboardLayout";
import type { AnimPreset } from "../types/cadence";

interface Keyboard3DStageProps {
  selectedVk: number;
  pressedVk: number | null;
  animPreset: AnimPreset;
  animIntensity: number;
  animSpeed: number;
  onSelectKey: (vk: number, label: string) => void;
}

function renderLegend(k: KeycapDef) {
  switch (k.icon) {
    case "enter":
      return <CornerDownLeft size={12} strokeWidth={1.75} />;
    case "backspace":
      return <Delete size={12} strokeWidth={1.75} />;
    case "space":
      return <Space size={13} strokeWidth={1.75} />;
    case "up":
      return <ArrowUp size={11} strokeWidth={1.75} />;
    case "down":
      return <ArrowDown size={11} strokeWidth={1.75} />;
    case "left":
      return <ArrowLeft size={11} strokeWidth={1.75} />;
    case "right":
      return <ArrowRight size={11} strokeWidth={1.75} />;
    default:
      return k.label;
  }
}

export function Keyboard3DStage({
  selectedVk,
  pressedVk,
  animPreset,
  animIntensity,
  animSpeed,
  onSelectKey,
}: Keyboard3DStageProps) {
  const stageStyle = {
    "--anim-intensity": String(animIntensity),
    "--anim-speed": String(animSpeed),
  } as CSSProperties;

  return (
    <div
      className="stage-3d"
      data-anim-preset={animPreset}
      style={stageStyle}
    >
      <div className="kbd-grid-75" role="group" aria-label="3D Mechanical Keyboard">
        {KEYBOARD_75_ROWS.flat().map((k) => {
          const isSelected = selectedVk === k.vk;
          const isPressed = pressedVk === k.vk;
          return (
            <button
              key={`${k.vk}-${k.label}`}
              type="button"
              className={`key-well ${k.isFRow ? "key-well--frow" : ""}`}
              style={{ gridColumn: `span ${k.units}` }}
              data-selected={isSelected}
              data-pressed={isPressed}
              aria-label={k.label}
              aria-pressed={isSelected}
              onClick={() => onSelectKey(k.vk, k.label)}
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
        })}
      </div>
    </div>
  );
}
