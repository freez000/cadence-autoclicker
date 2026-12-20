import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import App from "../App";
import { GuiGuardBanner } from "../components/GuiGuardBanner";
import { HudOverlay } from "../components/HudOverlay";
import { t } from "../lib/i18n";
import {
  bridge,
  createDefaultStore,
  createDefaultTelemetry,
} from "../lib/tauriBridge";

afterEach(() => {
  vi.restoreAllMocks();
});

async function renderMainReady() {
  window.location.hash = "";
  const getStateSpy = vi.spyOn(bridge, "getState").mockResolvedValue({
    store: createDefaultStore(),
    telemetry: createDefaultTelemetry(),
    version: "0.1.0",
  });
  const utils = render(<App />);
  await waitFor(() => expect(getStateSpy).toHaveBeenCalledTimes(1));
  // Allow microtasks from Promise.all listener registration to settle inside act.
  await waitFor(() => expect(screen.getByText("v0.1.0")).toBeInTheDocument());
  return utils;
}

describe("Cadence App Flow", () => {
  it("navigates across all 4 tabs and manages macro steps", async () => {
    await renderMainReady();

    // Default tab: Mouse
    expect(screen.getByRole("button", { name: "Left Mouse Button" })).toBeInTheDocument();

    // Switch to Keyboard tab (3D 75% board)
    fireEvent.click(screen.getByRole("button", { name: "Clavier" }));
    expect(screen.getByRole("group", { name: "3D Mechanical Keyboard" })).toBeInTheDocument();

    // Switch to Macro tab: add, duplicate, reorder, and delete steps
    fireEvent.click(screen.getByRole("button", { name: "Macro" }));
    fireEvent.click(screen.getByRole("button", { name: "+ Touche" }));
    expect(screen.getByText("Key tap")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "+ Délai" }));
    expect(screen.getByText("Delay")).toBeInTheDocument();
    expect(screen.getByText("2 étapes")).toBeInTheDocument();

    // Duplicate first step
    const dupBtns = screen.getAllByRole("button", { name: "Dupliquer" });
    fireEvent.click(dupBtns[0]);
    expect(screen.getByText("3 étapes")).toBeInTheDocument();

    // Reorder step down
    const moveDownBtns = screen.getAllByRole("button", { name: "Move down" });
    fireEvent.click(moveDownBtns[0]);
    expect(screen.getByText("3 étapes")).toBeInTheDocument();

    // Delete first step
    const delBtns = screen.getAllByRole("button", { name: "Supprimer" });
    fireEvent.click(delBtns[0]);
    expect(screen.getByText("2 étapes")).toBeInTheDocument();

    // Switch to Settings tab and change 3D animation preset
    fireEvent.click(screen.getByRole("button", { name: "Paramètres" }));
    const pulseCard = screen.getByRole("button", { name: /Crisp Pulse/i });
    fireEvent.click(pulseCard);
    expect(pulseCard).toHaveAttribute("data-active", "true");
  });

  it("opens and cancels interactive Key Capture modal", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "F6" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /ESC \/ Annuler/i }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("creates and switches profiles from titlebar dropdown", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Profils" }));
    fireEvent.click(screen.getByRole("button", { name: "Nouveau profil" }));
    expect(screen.getByRole("button", { name: "Profils" })).toHaveTextContent("Profile 2");
  });

  it("switches HUD corner preset and toggles FR/EN language in Settings", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Paramètres" }));
    fireEvent.click(screen.getByRole("button", { name: "HUD flottant" }));
    const bottomLeftBtn = screen.getByRole("button", { name: "Bas gauche" });
    fireEvent.click(bottomLeftBtn);
    expect(bottomLeftBtn).toHaveClass("btn-inverted");

    fireEvent.click(screen.getByRole("button", { name: "Système" }));
    fireEvent.click(screen.getByRole("button", { name: "EN" }));
    expect(screen.getByRole("button", { name: "Settings" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mouse" })).toBeInTheDocument();
  });

  it("renders GuiGuardBanner messages for guard states", () => {
    const fr = t("fr");
    const { rerender, container } = render(<GuiGuardBanner guard="clear" strings={fr} />);
    expect(container.firstChild).toBeNull();

    rerender(<GuiGuardBanner guard="own_app_focused" strings={fr} />);
    expect(screen.getByRole("status")).toHaveTextContent(fr.guardOwnFocus);

    rerender(<GuiGuardBanner guard="cursor_over_gui" strings={fr} />);
    expect(screen.getByRole("status")).toHaveTextContent(fr.guardCursorGui);

    rerender(<GuiGuardBanner guard="target_window_lost" strings={fr} />);
    expect(screen.getByRole("status")).toHaveTextContent(fr.guardTargetLost);
  });

  it("renders Floating HUD overlay in IDLE, ACTIVE, and GUARD states", async () => {
    vi.spyOn(bridge, "getState").mockResolvedValueOnce({
      store: createDefaultStore(),
      telemetry: createDefaultTelemetry(),
      version: "0.1.0",
    });
    const { unmount } = render(<HudOverlay />);
    expect(await screen.findByText("IDLE")).toBeInTheDocument();
    expect(screen.getByText("All windows")).toBeInTheDocument();
    unmount();

    vi.spyOn(bridge, "getState").mockResolvedValueOnce({
      store: createDefaultStore(),
      telemetry: {
        ...createDefaultTelemetry(),
        mouse_running: true,
        effective_mouse_cps: 15.0,
        mouse_clicks: 42,
        target_window_label: "game.exe",
      },
      version: "0.1.0",
    });
    const activeView = render(<HudOverlay />);
    expect(await screen.findByText("ACTIVE")).toBeInTheDocument();
    expect(screen.getByText("15.0 CPS")).toBeInTheDocument();
    expect(screen.getByText("game.exe")).toBeInTheDocument();
    activeView.unmount();

    vi.spyOn(bridge, "getState").mockResolvedValueOnce({
      store: createDefaultStore(),
      telemetry: {
        ...createDefaultTelemetry(),
        mouse_running: true,
        guard: "own_app_focused",
      },
      version: "0.1.0",
    });
    render(<HudOverlay />);
    expect(await screen.findByText("GUARD")).toBeInTheDocument();
  });
});
