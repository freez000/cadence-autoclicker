import type { CSSProperties } from "react";

import type { AnimPreset, MouseButtonKind } from "../types/cadence";

interface Mouse3DStageProps {
  selectedButton: MouseButtonKind;
  pressedButton: MouseButtonKind | null;
  pressedButtons?: readonly MouseButtonKind[];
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
  pressedButtons,
  isRunning,
  animPreset,
  animIntensity,
  animSpeed,
  mini = false,
  onSelectAndTest,
}: Mouse3DStageProps) {
  const isPressed = (btn: MouseButtonKind) =>
    pressedButton === btn || Boolean(pressedButtons?.includes(btn));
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
      <div className={`mouse-rig-v3 ${mini ? "mouse-rig-v3--mini" : ""}`}>
        <svg
          className="mouse-svg"
          viewBox="0 0 164 256"
          fill="none"
          xmlns="http://www.w3.org/2000/svg"
          aria-hidden="true"
        >
          <defs>
            <linearGradient id="m-body-grad" x1="82" y1="8" x2="82" y2="248" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#1f1f1f" />
              <stop offset="35%" stopColor="#141414" />
              <stop offset="100%" stopColor="#0b0b0b" />
            </linearGradient>
            <linearGradient id="m-rim-grad" x1="82" y1="8" x2="82" y2="248" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#4c4c4c" />
              <stop offset="50%" stopColor="#2c2c2c" />
              <stop offset="100%" stopColor="#1e1e1e" />
            </linearGradient>
            <radialGradient id="m-crown-glow" cx="50%" cy="22%" r="60%">
              <stop offset="0%" stopColor="rgba(255,255,255,0.06)" />
              <stop offset="100%" stopColor="rgba(255,255,255,0)" />
            </radialGradient>
          </defs>
          {/* Ambient ground shadow */}
          <ellipse cx="82" cy="242" rx="58" ry="8" fill="#000000" opacity="0.65" />
          {/* Ergonomic unbroken outer silhouette */}
          <path
            d="M82 12 C122 12 146 36 149 78 C151 110 144 132 145 162 C146 206 128 242 82 242 C36 242 18 206 19 162 C20 132 13 110 15 78 C18 36 42 12 82 12 Z"
            fill="url(#m-body-grad)"
            stroke="url(#m-rim-grad)"
            strokeWidth="1.5"
          />
          {/* Subtle crown sheen */}
          <path
            d="M82 14 C120 14 143 37 146 78 C148 110 141 132 142 162 C143 204 126 239 82 239 C38 239 21 204 22 162 C23 132 16 110 18 78 C21 37 44 14 82 14 Z"
            fill="url(#m-crown-glow)"
          />
          {/* Subtle left thumb contour */}
          <path
            d="M21 106 C26 118 26 142 21 156"
            stroke="#2a2a2a"
            strokeWidth="1.2"
            strokeLinecap="round"
          />
          {/* Subtle right side contour */}
          <path
            d="M143 106 C138 118 138 142 143 156"
            stroke="#2a2a2a"
            strokeWidth="1.2"
            strokeLinecap="round"
          />
          {/* Horizontal seam below triggers */}
          <path
            d="M21 104 C44 109 120 109 143 104"
            stroke="#242424"
            strokeWidth="1.2"
          />
          {/* Center split seam */}
          <line x1="82" y1="13" x2="82" y2="107" stroke="#080808" strokeWidth="2.2" />
          {/* DPI indicator pip */}
          <circle cx="82" cy="96" r="1.6" fill="#3a3a3a" />
          {/* Subtle palm ridge arcs */}
          <path
            d="M54 196 Q82 204 110 196"
            stroke="#1f1f1f"
            strokeWidth="1"
            strokeLinecap="round"
          />
        </svg>

        {/* Interactive sculpted LMB trigger */}
        <button
          type="button"
          className="mouse-trigger mouse-trigger--left"
          data-selected={selectedButton === "left"}
          data-pressed={isPressed("left")}
          aria-label="Left Mouse Button"
          aria-pressed={selectedButton === "left"}
          onClick={() => onSelectAndTest("left")}
        >
          <span className="mouse-trigger-face">
            <span className="mouse-trigger-label">LMB</span>
          </span>
        </button>

        {/* Interactive sculpted RMB trigger */}
        <button
          type="button"
          className="mouse-trigger mouse-trigger--right"
          data-selected={selectedButton === "right"}
          data-pressed={isPressed("right")}
          aria-label="Right Mouse Button"
          aria-pressed={selectedButton === "right"}
          onClick={() => onSelectAndTest("right")}
        >
          <span className="mouse-trigger-face">
            <span className="mouse-trigger-label">RMB</span>
          </span>
        </button>

        {/* Centered knurled scroll wheel */}
        <button
          type="button"
          className="mouse-trigger mouse-trigger--wheel"
          data-selected={selectedButton === "middle"}
          data-pressed={isPressed("middle")}
          aria-label="Middle Mouse Button"
          aria-pressed={selectedButton === "middle"}
          onClick={() => onSelectAndTest("middle")}
        >
          <span className="mouse-wheel-slot">
            <span className="mouse-wheel-drum" />
          </span>
        </button>

        {/* Minimalist LED bar on palm */}
        <span className="mouse-led-bar" data-running={isRunning} aria-hidden="true" />
      </div>
    </div>
  );
}
