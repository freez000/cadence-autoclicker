import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { Keyboard3DStage } from "../components/Keyboard3DStage";
import { Mouse3DStage } from "../components/Mouse3DStage";

describe("3D Hardware Stages", () => {
  it("renders sculpted 3D mouse paddles and selects buttons on click", () => {
    const onSelect = vi.fn();
    const { container } = render(
      <Mouse3DStage
        selectedButton="left"
        pressedButton="right"
        isRunning={true}
        animPreset="mechanical"
        animIntensity={1.2}
        animSpeed={1.5}
        onSelectAndTest={onSelect}
      />
    );

    const stage = container.querySelector(".stage-3d");
    expect(stage).toHaveAttribute("data-anim-preset", "mechanical");

    const rightBtn = screen.getByRole("button", { name: "Right Mouse Button" });
    expect(rightBtn).toHaveAttribute("data-pressed", "true");
    fireEvent.click(rightBtn);
    expect(onSelect).toHaveBeenCalledWith("right");
  });

  it("renders 75% 3D mechanical keyboard and binds clicked keycap", () => {
    const onSelectKey = vi.fn();
    const { container } = render(
      <Keyboard3DStage
        selectedVk={0x45}
        pressedVk={null}
        animPreset="pulse"
        animIntensity={1}
        animSpeed={1}
        onSelectKey={onSelectKey}
      />
    );

    const stage = container.querySelector(".stage-3d");
    expect(stage).toHaveAttribute("data-anim-preset", "pulse");

    const eKey = screen.getByRole("button", { name: "E" });
    expect(eKey).toHaveAttribute("data-selected", "true");

    const wKey = screen.getByRole("button", { name: "W" });
    fireEvent.click(wKey);
    expect(onSelectKey).toHaveBeenCalledWith(0x57, "W");
  });
});
