import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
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

afterEach(async () => {
  await act(async () => {
    await Promise.resolve();
  });
  vi.restoreAllMocks();
});

async function renderMainReady() {
  window.location.hash = "";
  const getStateSpy = vi.spyOn(bridge, "getState").mockResolvedValue({
    store: createDefaultStore(),
    telemetry: createDefaultTelemetry(),
    version: "0.2.0",
  });
  vi.spyOn(bridge, "saveStore").mockImplementation(async (s) => s);
  const utils = render(<App />);
  await waitFor(() => expect(getStateSpy).toHaveBeenCalledTimes(1));
  await act(async () => {
    await Promise.resolve();
  });
  await waitFor(() => expect(screen.getByText("v0.2.0")).toBeInTheDocument());
  return utils;
}

describe("Cadence v0.2.0 Complete Interactive Coverage", () => {
  it("uses zero native HTML <select>, <input type=checkbox>, or <input type=range>", async () => {
    const { container } = await renderMainReady();

    for (const tabName of ["Souris", "Clavier", "Macro", "Paramètres"]) {
      fireEvent.click(screen.getByRole("button", { name: tabName }));
      expect(container.querySelectorAll("select")).toHaveLength(0);
      expect(container.querySelectorAll('input[type="checkbox"]')).toHaveLength(0);
      expect(container.querySelectorAll('input[type="range"]')).toHaveLength(0);
    }
  });

  it("hides 3D mouse by default and toggles it on/off cleanly", async () => {
    await renderMainReady();
    expect(screen.queryByRole("button", { name: "Left Mouse Button" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Afficher la souris 3D" }));
    expect(screen.getByRole("button", { name: "Left Mouse Button" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Afficher la souris 3D" }));
    expect(screen.queryByRole("button", { name: "Left Mouse Button" })).not.toBeInTheDocument();
  });

  it("exercises Mouse tab fixed-point reticle toggle, rate/jitter/button/stop controls", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Intervalle" }));
    expect(screen.getByLabelText("Interval ms")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "CPS" }));
    expect(screen.getByLabelText("CPS value")).toBeInTheDocument();

    // Fixed point reveals X/Y steppers, Pick button, and screen reticle toggle
    fireEvent.click(screen.getByRole("button", { name: "Coordonnées fixes" }));
    expect(screen.getByLabelText("Fixed X")).toBeInTheDocument();
    expect(screen.getByLabelText("Fixed Y")).toBeInTheDocument();
    const reticleSwitch = screen.getByRole("switch", { name: "Afficher le marqueur sur l'écran" });
    expect(reticleSwitch).toHaveAttribute("aria-checked", "true");
    fireEvent.click(reticleSwitch);
    expect(reticleSwitch).toHaveAttribute("aria-checked", "false");

    // Pick button opens capture modal
    fireEvent.click(screen.getByRole("button", { name: "Choisir" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    fireEvent.keyDown(window, { code: "Escape", key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    // Button & click type & stop condition
    fireEvent.click(screen.getByRole("button", { name: "Droit" }));
    fireEvent.click(screen.getByRole("button", { name: "Double" }));
    fireEvent.click(screen.getByRole("button", { name: "Nombre de clics" }));
    expect(screen.getByLabelText("Limit value")).toBeInTheDocument();
  });

  it("captures keys reliably via DOM fallback (KeyG, Escape, Backspace)", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "F6" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    fireEvent.keyDown(window, { code: "KeyG", key: "g", ctrlKey: true });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "CTRL + G" })).toBeInTheDocument();

    // Backspace clears binding
    fireEvent.click(screen.getByRole("button", { name: "CTRL + G" }));
    fireEvent.keyDown(window, { code: "Backspace", key: "Backspace" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "--" })).toBeInTheDocument();
  });

  it("animates full 104-key keyboard live when live_gui_preview is enabled and respects off", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Clavier" }));
    const aKey = screen.getByRole("button", { name: "A" });
    fireEvent.keyDown(window, { code: "KeyA", key: "a" });
    expect(aKey).toHaveAttribute("data-pressed", "true");

    // Switch animation preset to Off -> pressing key must NOT illuminate
    fireEvent.click(screen.getByRole("button", { name: "Paramètres" }));
    fireEvent.click(screen.getByRole("button", { name: /Reduced \/ Off/i }));
    fireEvent.click(screen.getByRole("button", { name: "Clavier" }));
    const wKey = screen.getByRole("button", { name: "W" });
    fireEvent.keyDown(window, { code: "KeyW", key: "w" });
    expect(wKey).toHaveAttribute("data-pressed", "false");
  });

  it("manages Macro steps cleanly without horizontal mini stage", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Macro" }));
    fireEvent.click(screen.getByRole("button", { name: "+ Touche" }));
    expect(screen.getByText("Key tap")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "+ Délai" }));
    expect(screen.getByText("2 étapes")).toBeInTheDocument();

    fireEvent.click(screen.getAllByRole("button", { name: "Dupliquer" })[0]);
    expect(screen.getByText("3 étapes")).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole("button", { name: "Move down" })[0]);
    fireEvent.click(screen.getAllByRole("button", { name: "Supprimer" })[0]);
    expect(screen.getByText("2 étapes")).toBeInTheDocument();

    // Repeat mode & speed buttons
    fireEvent.click(screen.getByRole("button", { name: "Nombre" }));
    expect(screen.getByLabelText("Repeat count")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "2x" }));

    // Clear all steps
    fireEvent.click(screen.getByRole("button", { name: "Vider" }));
    expect(screen.getByText("0 étapes")).toBeInTheDocument();
  });

  it("opens interactive Target Window picker & Panic Stop capture directly from Footer", async () => {
    vi.spyOn(bridge, "listOpenWindows").mockResolvedValue([
      { hwnd: 9001, pid: 1234, title: "Notepad", process_name: "notepad.exe" },
    ]);
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Target window picker" }));
    const opt = await screen.findByRole("option", { name: /Notepad/i });
    fireEvent.click(opt);
    expect(screen.getByRole("button", { name: "Target window picker" })).toHaveTextContent("notepad.exe");

    // Clicking Panic Stop in footer launches capture modal directly
    fireEvent.click(screen.getByRole("button", { name: "Arrêt d'urgence" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    fireEvent.keyDown(window, { code: "F10", key: "F10" });
    expect(screen.getByRole("button", { name: "Arrêt d'urgence" })).toHaveTextContent("F10");
  });

  it("replaces browser right-click menu with custom monochrome context menu and blocks F11", async () => {
    const { container } = await renderMainReady();

    const shell = container.querySelector(".app-shell")!;
    const ctxEvent = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 200, clientY: 160 });
    shell.dispatchEvent(ctxEvent);
    expect(ctxEvent.defaultPrevented).toBe(true);
    expect(await screen.findByRole("menu")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("menuitem", { name: "Paramètres" }));
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "HUD flottant" })).toBeInTheDocument();

    // F11 fullscreen blocked
    const f11 = new KeyboardEvent("keydown", { key: "F11", code: "F11", cancelable: true });
    window.dispatchEvent(f11);
    expect(f11.defaultPrevented).toBe(true);
  });

  it("switches Settings HUD corner, 3D toggles, and FR/EN language", async () => {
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

  it("renders GuiGuardBanner and Floating HUD states", async () => {
    const fr = t("fr");
    const { rerender, container } = render(<GuiGuardBanner guard="clear" strings={fr} />);
    expect(container.firstChild).toBeNull();
    rerender(<GuiGuardBanner guard="own_app_focused" strings={fr} />);
    expect(screen.getByRole("status")).toHaveTextContent(fr.guardOwnFocus);
    rerender(<GuiGuardBanner guard="clear" warning="Hook error" strings={fr} />);
    expect(screen.getByRole("status")).toHaveTextContent("Hook error");

    vi.spyOn(bridge, "getState").mockResolvedValueOnce({
      store: createDefaultStore(),
      telemetry: {
        ...createDefaultTelemetry(),
        mouse_running: true,
        effective_mouse_cps: 15.0,
        target_window_label: "game.exe",
      },
      version: "0.2.0",
    });
    const hud = render(<HudOverlay />);
    expect(await screen.findByText("ACTIVE")).toBeInTheDocument();
    expect(screen.getByText("15.0 CPS")).toBeInTheDocument();
    hud.unmount();
  });
});
