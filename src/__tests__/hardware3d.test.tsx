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

  it("renders full-size 104-key keyboard (main, nav, arrows, numpad)", () => {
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
    expect(screen.getByRole("button", { name: "ESC" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "F12" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "HOME" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "UP" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "NUM0" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "NUM+" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "NUM ENTER" })).toBeInTheDocument();

    const eKey = screen.getByRole("button", { name: "E" });
    expect(eKey).toHaveAttribute("data-selected", "true");

    fireEvent.click(screen.getByRole("button", { name: "W" }));
    expect(onSelectKey).toHaveBeenCalledWith(0x57, "W");
  });

  it("supports all 4 animation presets including off", () => {
    const { rerender, container } = render(
      <Keyboard3DStage
        selectedVk={0x45}
        pressedVk={0x45}
        animPreset="mechanical"
        animIntensity={1}
        animSpeed={1}
        onSelectKey={() => {}}
      />
    );
    for (const preset of ["mechanical", "pulse", "flat", "off"] as const) {
      rerender(
        <Keyboard3DStage
          selectedVk={0x45}
          pressedVk={0x45}
          animPreset={preset}
          animIntensity={1}
          animSpeed={1}
          onSelectKey={() => {}}
        />
      );
      expect(container.querySelector(".stage-3d")).toHaveAttribute("data-anim-preset", preset);
    }
  });
});
