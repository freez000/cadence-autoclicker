import type { CSSProperties } from "react";

import type { AnimPreset, MouseButtonKind } from "../types/cadence";

interface Mouse3DStageProps {
  selectedButton: MouseButtonKind;
  pressedButton: MouseButtonKind | null;
  isRunning: boolean;
  animPreset: AnimPreset;
  animIntensity: number;
  animSpeed: number;
  mini?: boolean;
  onSelectAndTest: (button: MouseButtonKind) => void;
}

export function Mouse3DStage({
  selectedButton,
  pressedButton,
  isRunning,
  animPreset,
  animIntensity,
  animSpeed,
  mini = false,
  onSelectAndTest,
}: Mouse3DStageProps) {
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
      <div className={`mouse-rig ${mini ? "mouse-rig--mini" : ""}`}>
        <div className="mouse-base-plinth" aria-hidden="true" />
        <div className="mouse-shell">
          <div className="mouse-paddles">
            <button
              type="button"
              className="mouse-paddle mouse-paddle--left"
              data-selected={selectedButton === "left"}
              data-pressed={pressedButton === "left"}
              aria-label="Left Mouse Button"
              aria-pressed={selectedButton === "left"}
              onClick={() => onSelectAndTest("left")}
            >
              <span className="mouse-paddle-skirt" aria-hidden="true" />
              <span className="mouse-paddle-face">
                <span className="mouse-stamp">LMB</span>
              </span>
            </button>

            <button
              type="button"
              className="mouse-paddle mouse-paddle--middle"
              data-selected={selectedButton === "middle"}
              data-pressed={pressedButton === "middle"}
              aria-label="Middle Mouse Button"
              aria-pressed={selectedButton === "middle"}
              onClick={() => onSelectAndTest("middle")}
            >
              <span className="mouse-wheel-well">
                <span className="mouse-paddle-face mouse-wheel-knurl" />
              </span>
            </button>

            <button
              type="button"
              className="mouse-paddle mouse-paddle--right"
              data-selected={selectedButton === "right"}
              data-pressed={pressedButton === "right"}
              aria-label="Right Mouse Button"
              aria-pressed={selectedButton === "right"}
              onClick={() => onSelectAndTest("right")}
            >
              <span className="mouse-paddle-skirt" aria-hidden="true" />
              <span className="mouse-paddle-face">
                <span className="mouse-stamp">RMB</span>
              </span>
            </button>
          </div>

          <div className="mouse-palm">
            <span className="mouse-palm-emblem" data-running={isRunning} />
          </div>
        </div>
      </div>
    </div>
  );
}
