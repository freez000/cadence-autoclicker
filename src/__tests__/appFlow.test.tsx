import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import App from "../App";
import { GuiGuardBanner } from "../components/GuiGuardBanner";
import { HudOverlay } from "../components/HudOverlay";
import { MonoTooltip } from "../components/ui/MonoTooltip";
import { t } from "../lib/i18n";
import { resetInputVisualStore } from "../lib/inputVisualStore";
import {
  bridge,
  createDefaultStore,
  createDefaultTelemetry,
} from "../lib/tauriBridge";

afterEach(async () => {
  await act(async () => {
    await Promise.resolve();
  });
  resetInputVisualStore();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

async function renderMainReady() {
  window.location.hash = "";
  const getStateSpy = vi.spyOn(bridge, "getState").mockResolvedValue({
    store: createDefaultStore(),
    telemetry: createDefaultTelemetry(),
    version: "0.5.1",
  });
  vi.spyOn(bridge, "saveStore").mockImplementation(async (s) => s);
  const utils = render(<App />);
  await waitFor(() => expect(getStateSpy).toHaveBeenCalledTimes(1));
  await act(async () => {
    await Promise.resolve();
  });
  await waitFor(() => expect(screen.getByText("v0.5.1")).toBeInTheDocument());
  return utils;
}

describe("Cadence v0.5.1 Complete Interactive Coverage", () => {
  it("defaults to English UI and shows sleek 3D mouse by default", async () => {
    await renderMainReady();
    expect(screen.getByRole("button", { name: "Mouse" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Keyboard" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Macro" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Settings" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Left Mouse Button" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Hide 3D mouse" })).toBeInTheDocument();
  });

  it("uses zero native HTML <select>, <input type=checkbox>, <input type=range>, or <input type=number>", async () => {
    const { container } = await renderMainReady();

    for (const tabName of ["Mouse", "Keyboard", "Macro", "Settings"]) {
      fireEvent.click(screen.getByRole("button", { name: tabName }));
      expect(container.querySelectorAll("select")).toHaveLength(0);
      expect(container.querySelectorAll('input[type="checkbox"]')).toHaveLength(0);
      expect(container.querySelectorAll('input[type="range"]')).toHaveLength(0);
      expect(container.querySelectorAll('input[type="number"]')).toHaveLength(0);
    }
  });

  it("toggles 3D mouse and 3D keyboard with accurate Hide/Show labels", async () => {
    await renderMainReady();
    expect(screen.getByRole("button", { name: "Left Mouse Button" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Hide 3D mouse" }));
    expect(screen.queryByRole("button", { name: "Left Mouse Button" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Show 3D mouse" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Show 3D mouse" }));
    expect(screen.getByRole("button", { name: "Left Mouse Button" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Keyboard" }));
    fireEvent.click(screen.getByRole("button", { name: "Hide 3D keyboard" }));
    expect(screen.getByRole("button", { name: "Show 3D keyboard" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Show 3D keyboard" }));
    expect(screen.getByRole("button", { name: "Hide 3D keyboard" })).toBeInTheDocument();
  });

  it("exercises Mouse fixed-point delivery modes (Background, Snap & Return, Move cursor) and reticle toggle", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Interval" }));
    expect(screen.getByLabelText("Interval ms")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "CPS" }));
    expect(screen.getByLabelText("CPS value")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Fixed point" }));
    expect(screen.getByLabelText("Fixed X")).toBeInTheDocument();
    expect(screen.getByLabelText("Fixed Y")).toBeInTheDocument();

    // Default delivery is Background
    const bgBtn = screen.getByRole("button", { name: "Background" });
    const snapBtn = screen.getByRole("button", { name: "Snap & Return" });
    const stdBtn = screen.getByRole("button", { name: "Move cursor" });
    expect(bgBtn).toHaveAttribute("data-active", "true");

    fireEvent.click(snapBtn);
    expect(snapBtn).toHaveAttribute("data-active", "true");
    fireEvent.click(stdBtn);
    expect(stdBtn).toHaveAttribute("data-active", "true");
    fireEvent.click(bgBtn);
    expect(bgBtn).toHaveAttribute("data-active", "true");

    const reticleSwitch = screen.getByRole("switch", { name: "Show target reticle on screen" });
    expect(reticleSwitch).toHaveAttribute("aria-checked", "true");
    fireEvent.click(reticleSwitch);
    expect(reticleSwitch).toHaveAttribute("aria-checked", "false");

    fireEvent.click(screen.getByRole("button", { name: "Pick" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    fireEvent.keyDown(window, { code: "Escape", key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Right" }));
    fireEvent.click(screen.getByRole("button", { name: "Double" }));
    fireEvent.click(screen.getByRole("button", { name: "Click count" }));
    expect(screen.getByLabelText("Limit value")).toBeInTheDocument();
  });

  it("captures keys reliably via DOM fallback (KeyG, Escape, Backspace)", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "F6" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    fireEvent.keyDown(window, { code: "KeyG", key: "g", ctrlKey: true });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "CTRL + G" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "CTRL + G" }));
    fireEvent.keyDown(window, { code: "Backspace", key: "Backspace" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "--" })).toBeInTheDocument();
  });

  it("animates full 104-key keyboard live when live_gui_preview is enabled and respects off", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Keyboard" }));
    const aKey = screen.getByRole("button", { name: "A" });
    fireEvent.keyDown(window, { code: "KeyA", key: "a" });
    expect(aKey).toHaveAttribute("data-pressed", "true");

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(screen.getByRole("button", { name: /Reduced \/ Off/i }));
    fireEvent.click(screen.getByRole("button", { name: "Keyboard" }));
    const wKey = screen.getByRole("button", { name: "W" });
    fireEvent.keyDown(window, { code: "KeyW", key: "w" });
    expect(wKey).toHaveAttribute("data-pressed", "false");
  });

  it("builds Macro E -> S -> F -> 3x F + L-Click, apply-all gap, mute, rename, and duplicate", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Macro" }));
    const quick = screen.getByLabelText("Quick key sequence");

    // Chain E, S, F via Quick Sequence
    fireEvent.keyDown(quick, { key: "e", code: "KeyE" });
    fireEvent.keyDown(quick, { key: "s", code: "KeyS" });
    fireEvent.keyDown(quick, { key: "f", code: "KeyF" });
    expect(screen.getByText("3 steps")).toBeInTheDocument();

    // Bump F (step 3) repeat to x3
    const incF = screen.getByRole("button", { name: "Increase repeat step 3" });
    fireEvent.click(incF);
    fireEvent.click(incF);
    expect(screen.getByTestId("step-repeat-2")).toHaveTextContent("x3");

    // Add + L-Click
    fireEvent.click(screen.getByRole("button", { name: "+ L-Click" }));
    expect(screen.getByText("4 steps")).toBeInTheDocument();

    // Apply default gap to all steps (custom text/numeric input, zero native spinner)
    const gapInput = screen.getByLabelText("Default gap");
    fireEvent.change(gapInput, { target: { value: "120" } });
    fireEvent.click(screen.getByRole("button", { name: "Apply all" }));
    const delayBtn = screen.getByLabelText("Delay after step 1");
    expect(delayBtn).toHaveTextContent("120");
    fireEvent.click(delayBtn);
    const delayInput = screen.getByLabelText("Delay after step 1") as HTMLInputElement;
    expect(delayInput.tagName).toBe("INPUT");
    expect(delayInput).toHaveValue("120");
    fireEvent.keyDown(delayInput, { key: "Enter" });
    expect(screen.getByLabelText("Delay after step 1").tagName).toBe("BUTTON");

    // Mute step 2 (S)
    const muteBtns = screen.getAllByRole("button", { name: "Disable step" });
    fireEvent.click(muteBtns[1]);
    expect(screen.getAllByRole("button", { name: "Enable step" })).toHaveLength(1);

    // Rename & Duplicate macro
    fireEvent.click(screen.getByRole("button", { name: "Rename macro" }));
    const nameInput = screen.getByLabelText("Macro name");
    fireEvent.change(nameInput, { target: { value: "Combo ESF" } });
    fireEvent.keyDown(nameInput, { key: "Enter" });
    expect(screen.getByRole("button", { name: "Macro selector" })).toHaveTextContent("Combo ESF");

    fireEvent.click(screen.getByRole("button", { name: "Duplicate macro" }));
    expect(screen.getByRole("button", { name: "Macro selector" })).toHaveTextContent(
      "Combo ESF (copy)"
    );

    // Replay target toggle (Direct | Window)
    const winBtn = screen.getByRole("button", { name: "Window" });
    fireEvent.click(winBtn);
    expect(winBtn).toHaveAttribute("data-active", "true");
    expect(screen.getByText("No window captured")).toBeInTheDocument();

    // Playback trigger mode
    fireEvent.click(screen.getByRole("button", { name: "Hold" }));

    // Repeat mode & speed
    fireEvent.click(screen.getByRole("button", { name: "Count" }));
    expect(screen.getByLabelText("Repeat count")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "2x" }));

    // Clear all
    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(screen.getByText("0 steps")).toBeInTheDocument();
  });

  it("opens Macro Record sub-menu (Live & Game window) and supports pointer drag-and-drop reorder", async () => {
    vi.spyOn(bridge, "listOpenWindows").mockResolvedValue([
      { hwnd: 7001, pid: 4321, title: "MyGame", process_name: "mygame.exe" },
    ]);
    const startSessionSpy = vi
      .spyOn(bridge, "startMacroRecordingSession")
      .mockResolvedValue(createDefaultTelemetry());
    await renderMainReady();

    // Verify colored Pin (amber) & HUD (blue) classes on titlebar buttons
    expect(screen.getByRole("button", { name: "Always on top" })).toHaveClass("icon-btn--pin");
    expect(screen.getByRole("button", { name: "Toggle floating HUD" })).toHaveClass("icon-btn--hud");

    fireEvent.click(screen.getByRole("button", { name: "Macro" }));

    // Open Record sub-menu popover via single unified Record button (no split chevron)
    expect(document.querySelector(".macro-split-chevron")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Record" }));
    const dialog = await screen.findByRole("dialog", { name: "Record" });
    expect(dialog).toBeInTheDocument();

    // Switch to Game window mode, choose window, select 3s countdown, launch session
    fireEvent.click(screen.getByRole("button", { name: "Game window" }));
    fireEvent.click(screen.getByRole("button", { name: "Select game window" }));
    fireEvent.click(await screen.findByRole("option", { name: /MyGame/i }));
    fireEvent.click(screen.getByRole("button", { name: "3s" }));
    fireEvent.click(screen.getByRole("button", { name: "Start capture" }));

    await waitFor(() =>
      expect(startSessionSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          mode: "window",
          target_hwnd: 7001,
          target_label: "mygame.exe",
          countdown_secs: 3,
          active_macro_id: "macro-1",
          block_name_prefix: "Recording",
        })
      )
    );

    // Chain 2 keys and reorder via pointer drag-and-drop
    const quick = screen.getByLabelText("Quick key sequence");
    fireEvent.keyDown(quick, { key: "a", code: "KeyA" });
    fireEvent.keyDown(quick, { key: "b", code: "KeyB" });

    const rows = document.querySelectorAll(".macro-row");
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent("A");
    expect(rows[1]).toHaveTextContent("B");

    vi.spyOn(rows[0], "getBoundingClientRect").mockReturnValue({
      top: 100,
      bottom: 132,
      left: 0,
      right: 400,
      width: 400,
      height: 32,
      x: 0,
      y: 100,
      toJSON: () => {},
    });
    vi.spyOn(rows[1], "getBoundingClientRect").mockReturnValue({
      top: 132,
      bottom: 164,
      left: 0,
      right: 400,
      width: 400,
      height: 32,
      x: 0,
      y: 132,
      toJSON: () => {},
    });

    const handle0 = screen.getByLabelText("Drag step 1");
    act(() => {
      handle0.dispatchEvent(new MouseEvent("pointerdown", { clientY: 116, bubbles: true }));
      window.dispatchEvent(new MouseEvent("pointermove", { clientY: 155, bubbles: true }));
      window.dispatchEvent(new MouseEvent("pointerup", { bubbles: true }));
    });

    const reordered = document.querySelectorAll(".macro-row");
    expect(reordered[0]).toHaveTextContent("B");
    expect(reordered[1]).toHaveTextContent("A");

    // Drag step B directly into a newly created empty block
    fireEvent.click(screen.getByRole("button", { name: "+ Block" }));
    const withBlock = document.querySelectorAll(".macro-row");
    expect(withBlock).toHaveLength(3);
    vi.spyOn(withBlock[0], "getBoundingClientRect").mockReturnValue({
      top: 100, bottom: 132, left: 0, right: 400, width: 400, height: 32, x: 0, y: 100, toJSON: () => {},
    });
    vi.spyOn(withBlock[1], "getBoundingClientRect").mockReturnValue({
      top: 132, bottom: 164, left: 0, right: 400, width: 400, height: 32, x: 0, y: 132, toJSON: () => {},
    });
    vi.spyOn(withBlock[2], "getBoundingClientRect").mockReturnValue({
      top: 164, bottom: 196, left: 0, right: 400, width: 400, height: 32, x: 0, y: 164, toJSON: () => {},
    });
    const dragB = screen.getByLabelText("Drag step 1");
    act(() => {
      dragB.dispatchEvent(new MouseEvent("pointerdown", { clientY: 116, bubbles: true }));
      window.dispatchEvent(new MouseEvent("pointermove", { clientY: 180, bubbles: true }));
      window.dispatchEvent(new MouseEvent("pointerup", { bubbles: true }));
    });
    // Now row 01 is A, row 02 is Block 1 (expanded) containing 02.1 = B
    const nestedRows = document.querySelectorAll(".macro-row");
    expect(nestedRows).toHaveLength(3);
    expect(nestedRows[0]).toHaveTextContent("A");
    expect(nestedRows[1]).toHaveTextContent("Block 1");
    expect(nestedRows[2]).toHaveTextContent("B");
  });

  it("renders VS Code syntax-highlighted JSON editor, localized names, MousePath, and live step highlight", async () => {
    let stepListener: ((idx: number | null) => void) | null = null;
    vi.spyOn(bridge, "onMacroStep").mockImplementation(async (cb) => {
      stepListener = cb;
      return () => {};
    });

    const baseStore = createDefaultStore();
    baseStore.profiles[0].macro_config.macros[0].steps = [
      {
        type: "mouse_path",
        id: "mp-1",
        points: [
          { x: 10, y: 20, dt_ms: 0 },
          { x: 50, y: 80, dt_ms: 35 },
        ],
        delay_after_ms: 60,
        enabled: true,
      },
    ];
    window.location.hash = "";
    vi.spyOn(bridge, "getState").mockResolvedValue({
      store: baseStore,
      telemetry: { ...createDefaultTelemetry(), macro_running: true, macro_step_index: null },
      version: "0.5.1",
    });
    vi.spyOn(bridge, "saveStore").mockImplementation(async (s) => s);
    const { container } = render(<App />);
    await waitFor(() => expect(screen.getByText("v0.5.1")).toBeInTheDocument());

    // Verify MousePath block renders compactly
    fireEvent.click(screen.getByRole("button", { name: "Macro" }));
    expect(screen.getByText("Mouse path")).toBeInTheDocument();
    expect(screen.getAllByText(/2 pts/).length).toBeGreaterThanOrEqual(1);

    // Unthrottled macro-step event highlights row green immediately
    act(() => {
      stepListener?.(0);
    });
    expect(document.querySelector(".macro-row")).toHaveAttribute("data-executing", "true");

    // VS Code syntax-highlighted JSON editor (non-resizable)
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const settingsNav = screen.getByRole("navigation", { name: "Settings sections" });
    fireEvent.click(within(settingsNav).getByRole("button", { name: "Profiles" }));
    const editorViewer = screen.getByLabelText("Profile JSON editor");
    fireEvent.click(editorViewer);
    const editor = screen.getByLabelText("Profile JSON editor");
    fireEvent.change(editor, {
      target: { value: '{"name":"Demo","cps":12,"enabled":true}' },
    });
    expect(container.querySelector(".json-tok-key")).toBeInTheDocument();
    expect(container.querySelector(".json-tok-string")).toBeInTheDocument();
    expect(container.querySelector(".json-tok-number")).toBeInTheDocument();
    expect(container.querySelector(".json-tok-bool")).toBeInTheDocument();

    // Switch to French and verify localized Profile & Sequence creation names
    fireEvent.click(within(settingsNav).getByRole("button", { name: "System" }));
    fireEvent.click(screen.getByRole("button", { name: "FR" }));
    fireEvent.click(within(settingsNav).getByRole("button", { name: "Profils" }));
    fireEvent.click(screen.getByRole("button", { name: "Nouveau profil" }));
    expect(screen.getAllByText("Profil 2").length).toBeGreaterThanOrEqual(1);

    fireEvent.click(screen.getByRole("button", { name: "Macro" }));
    fireEvent.click(screen.getByRole("button", { name: "New macro" }));
    expect(screen.getByRole("button", { name: "Macro selector" })).toHaveTextContent("Séquence 2");
  });

  it("supports .cadseq/.cadprof Explorer import-export, expandable & decomposable blocks, auto-JSON, green active badge, and multi-profile scroll list", async () => {
    const expSeqSpy = vi.spyOn(bridge, "exportSequenceFile").mockResolvedValue("combo.cadseq");
    const impSeqSpy = vi.spyOn(bridge, "importSequenceFile").mockResolvedValue(null);
    const expProfSpy = vi.spyOn(bridge, "exportProfileFile").mockResolvedValue("default.cadprof");
    const impProfSpy = vi.spyOn(bridge, "importProfileFile").mockResolvedValue(null);

    const store = createDefaultStore();
    store.profiles[0].macro_config.macros[0].steps = [
      {
        type: "group",
        id: "grp-1",
        name: "Capture",
        repeat: 1,
        delay_after_ms: 0,
        enabled: true,
        steps: [
          {
            type: "key_tap",
            id: "k-1",
            vk: 69,
            label: "E",
            dwell_ms: 25,
            extended: false,
            ctrl: false,
            alt: false,
            shift: false,
            repeat: 2,
            delay_after_ms: 40,
            enabled: true,
          },
          {
            type: "mouse_path",
            id: "mp-in",
            points: [
              { x: 10, y: 20, dt_ms: 0 },
              { x: 50, y: 80, dt_ms: 25 },
            ],
            delay_after_ms: 30,
            enabled: true,
          },
        ],
      },
    ];
    window.location.hash = "";
    vi.spyOn(bridge, "getState").mockResolvedValue({
      store,
      telemetry: createDefaultTelemetry(),
      version: "0.4.3",
    });
    vi.spyOn(bridge, "saveStore").mockImplementation(async (s) => s);

    const { container } = render(<App />);
    await waitFor(() => expect(screen.getByText("v0.4.3")).toBeInTheDocument());

    // Macro toolbar import/export buttons
    fireEvent.click(screen.getByRole("button", { name: "Macro" }));
    fireEvent.click(screen.getByRole("button", { name: "Import sequence (.cadseq)" }));
    fireEvent.click(screen.getByRole("button", { name: "Export sequence (.cadseq)" }));
    await waitFor(() => {
      expect(impSeqSpy).toHaveBeenCalledTimes(1);
      expect(expSeqSpy).toHaveBeenCalledWith("macro-1");
    });

    // Expand group block and inspect child steps
    fireEvent.click(screen.getByRole("button", { name: "Expand block" }));
    expect(screen.getByText("01.1")).toBeInTheDocument();
    expect(screen.getByText("01.2")).toBeInTheDocument();

    // Decompose group block into top-level steps
    const unpackBtns = screen.getAllByRole("button", { name: "Decompose block" });
    fireEvent.click(unpackBtns[0]);
    expect(container.querySelectorAll(".macro-row")).toHaveLength(2);
    expect(screen.getByText("Mouse path")).toBeInTheDocument();

    // Decompose MousePath into individual MouseMove rows
    const unpackPathBtn = screen.getAllByRole("button", { name: "Decompose block" })[0];
    fireEvent.click(unpackPathBtn);
    expect(container.querySelectorAll(".macro-row")).toHaveLength(3);
    expect(screen.getAllByText("Move")).toHaveLength(2);

    // Settings -> Profiles auto-displays highlighted JSON, green active badge, and file import/export
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const settingsNav = screen.getByRole("navigation", { name: "Settings sections" });
    fireEvent.click(within(settingsNav).getByRole("button", { name: "Profiles" }));

    expect(container.querySelector(".json-tok-key")).toBeInTheDocument();
    expect(screen.getByTestId("profile-active-badge")).toBeInTheDocument();
    expect(container.querySelector(".profile-active-dot")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Import file" }));
    fireEvent.click(screen.getByRole("button", { name: "Export file" }));
    await waitFor(() => {
      expect(impProfSpy).toHaveBeenCalledTimes(1);
      expect(expProfSpy).toHaveBeenCalledWith("default");
    });

    // Creating many profiles keeps distinct .profile-card rows inside scrollable container
    for (let i = 0; i < 6; i += 1) {
      fireEvent.click(screen.getByRole("button", { name: "New profile" }));
    }
    expect(container.querySelectorAll(".profiles-cards-scroll .profile-card")).toHaveLength(7);
  });

  it("handles v0.4.3 fixes: recursive Apply-all in Group, mouse_move inspector, stale window guard, DOM F9 stop", async () => {
    const stopRecSpy = vi.spyOn(bridge, "stopMacroRecording").mockResolvedValue([]);
    vi.spyOn(bridge, "listOpenWindows").mockResolvedValue([]);

    const store = createDefaultStore();
    store.profiles[0].macro_config.record_mode = "window";
    store.profiles[0].macro_config.macros[0].captured_window_hwnd = 999999; // stale dead HWND
    store.profiles[0].macro_config.macros[0].captured_window_label = "OldGame.exe";
    store.profiles[0].macro_config.macros[0].default_gap_ms = 123;
    store.profiles[0].macro_config.macros[0].steps = [
      {
        type: "mouse_move",
        id: "mm-1",
        x: 150,
        y: 250,
        delay_after_ms: 40,
        enabled: true,
      },
      {
        type: "group",
        id: "g-1",
        name: "Block",
        repeat: 1,
        delay_after_ms: 0,
        enabled: true,
        steps: [
          {
            type: "key_tap",
            id: "kt-1",
            vk: 69,
            label: "E",
            dwell_ms: 25,
            extended: false,
            ctrl: false,
            alt: false,
            shift: false,
            repeat: 1,
            delay_after_ms: 10,
            enabled: true,
          },
        ],
      },
    ];

    window.location.hash = "";
    vi.spyOn(bridge, "getState").mockResolvedValue({
      store,
      telemetry: { ...createDefaultTelemetry(), macro_recording: true },
      version: "0.4.3",
    });
    const saveSpy = vi.spyOn(bridge, "saveStore").mockImplementation(async (s) => s);

    render(<App />);
    await waitFor(() => expect(screen.getByText("v0.4.3")).toBeInTheDocument());

    fireEvent.click(screen.getByRole("button", { name: "Macro" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Stop (F9)" })).toBeInTheDocument());

    // DOM F9 keydown stops active recording immediately
    fireEvent.keyDown(window, { key: "F9", code: "F9" });
    await waitFor(() => expect(stopRecSpy).toHaveBeenCalledTimes(1));

    // mouse_move inspector has X/Y steppers and Pick button
    expect(screen.getByLabelText("Move X")).toBeInTheDocument();
    expect(screen.getByLabelText("Move Y")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Pick" })).toBeInTheDocument();

    // Apply all recurses into Group children
    fireEvent.click(screen.getByRole("button", { name: "Apply all" }));
    await waitFor(() => {
      const saved = saveSpy.mock.calls[saveSpy.mock.calls.length - 1]?.[0];
      const grp = saved?.profiles[0].macro_config.macros[0].steps[1];
      expect(grp?.type).toBe("group");
      if (grp?.type === "group" && grp.steps[0].type === "key_tap") {
        expect(grp.steps[0].delay_after_ms).toBe(123);
      }
    });
  });

  it("portal MonoTooltip appears after hover intent and never sticks after leave or mousedown", async () => {
    vi.useFakeTimers();
    const { unmount } = render(
      <MonoTooltip text="Helpful hint" delayMs={150}>
        <button type="button">Hover me</button>
      </MonoTooltip>
    );
    const btn = screen.getByRole("button", { name: "Hover me" });
    fireEvent.mouseEnter(btn);
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();

    act(() => {
      vi.advanceTimersByTime(160);
    });
    const tip = screen.getByRole("tooltip");
    expect(tip).toBeInTheDocument();
    expect(tip.parentElement).toBe(document.body);

    fireEvent.mouseLeave(btn);
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();

    fireEvent.mouseEnter(btn);
    act(() => {
      vi.advanceTimersByTime(160);
    });
    expect(screen.getByRole("tooltip")).toBeInTheDocument();
    fireEvent.mouseDown(btn);
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();

    unmount();
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  });

  it("opens interactive Target Window picker & Panic Stop capture directly from Footer with round dots", async () => {
    vi.spyOn(bridge, "listOpenWindows").mockResolvedValue([
      { hwnd: 9001, pid: 1234, title: "Notepad", process_name: "notepad.exe" },
    ]);
    const { container } = await renderMainReady();

    const dots = container.querySelectorAll(".status-footer .beacon");
    expect(dots).toHaveLength(3);
    dots.forEach((d) => expect(d).toHaveAttribute("data-state", "idle"));

    fireEvent.click(screen.getByRole("button", { name: "Target window picker" }));
    const opt = await screen.findByRole("option", { name: /Notepad/i });
    fireEvent.click(opt);
    expect(screen.getByRole("button", { name: "Target window picker" })).toHaveTextContent(
      "notepad.exe"
    );

    fireEvent.click(screen.getByRole("button", { name: "Panic stop" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    fireEvent.keyDown(window, { code: "F10", key: "F10" });
    expect(screen.getByRole("button", { name: "Panic stop" })).toHaveTextContent("F10");
  });

  it("replaces browser right-click menu with custom monochrome context menu and blocks F11", async () => {
    const { container } = await renderMainReady();

    const shell = container.querySelector(".app-shell")!;
    const ctxEvent = new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 200,
      clientY: 160,
    });
    shell.dispatchEvent(ctxEvent);
    expect(ctxEvent.defaultPrevented).toBe(true);
    expect(await screen.findByRole("menu")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("menuitem", { name: "Settings" }));
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Floating HUD" })).toBeInTheDocument();

    const f11 = new KeyboardEvent("keydown", { key: "F11", code: "F11", cancelable: true });
    window.dispatchEvent(f11);
    expect(f11.defaultPrevented).toBe(true);
  });

  it("switches Settings HUD corner and toggles EN <-> FR language", async () => {
    await renderMainReady();

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(screen.getByRole("button", { name: "Floating HUD" }));
    const bottomLeftBtn = screen.getByRole("button", { name: "Bottom left" });
    fireEvent.click(bottomLeftBtn);
    expect(bottomLeftBtn).toHaveClass("btn-inverted");

    fireEvent.click(screen.getByRole("button", { name: "System" }));
    fireEvent.click(screen.getByRole("button", { name: "FR" }));
    expect(screen.getByRole("button", { name: "Paramètres" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Souris" })).toBeInTheDocument();
  });

  it("renders GuiGuardBanner and Floating HUD states", async () => {
    const en = t("en");
    const { rerender, container } = render(<GuiGuardBanner guard="clear" strings={en} />);
    expect(container.firstChild).toBeNull();
    rerender(<GuiGuardBanner guard="own_app_focused" strings={en} />);
    expect(screen.getByRole("status")).toHaveTextContent(en.guardOwnFocus);
    rerender(<GuiGuardBanner guard="clear" warning="Hook error" strings={en} />);
    expect(screen.getByRole("status")).toHaveTextContent("Hook error");

    vi.spyOn(bridge, "getState").mockResolvedValueOnce({
      store: createDefaultStore(),
      telemetry: {
        ...createDefaultTelemetry(),
        mouse_running: true,
        effective_mouse_cps: 15.0,
        target_window_label: "game.exe",
      },
      version: "0.5.1",
    });
    const hud = render(<HudOverlay />);
    expect(await screen.findByText("ACTIVE")).toBeInTheDocument();
    expect(screen.getByText("15.0 CPS")).toBeInTheDocument();
    hud.unmount();
  });

  it("keeps 3D mouse buttons pressed while held past 300ms, supports multi-button hold, releases on mouseup, and clears on blur", async () => {
    await renderMainReady();
    vi.useFakeTimers();

    const lmb = screen.getByRole("button", { name: "Left Mouse Button" });
    const rmb = screen.getByRole("button", { name: "Right Mouse Button" });
    const mmb = screen.getByRole("button", { name: "Middle Mouse Button" });

    // Hold LMB + RMB + MMB simultaneously
    act(() => {
      window.dispatchEvent(new MouseEvent("mousedown", { button: 0, bubbles: true }));
      window.dispatchEvent(new MouseEvent("mousedown", { button: 2, bubbles: true }));
      window.dispatchEvent(new MouseEvent("mousedown", { button: 1, bubbles: true }));
    });
    expect(lmb).toHaveAttribute("data-pressed", "true");
    expect(rmb).toHaveAttribute("data-pressed", "true");
    expect(mmb).toHaveAttribute("data-pressed", "true");

    // Advance well past the old 115ms transient pulse timeout
    act(() => {
      vi.advanceTimersByTime(350);
    });
    expect(lmb).toHaveAttribute("data-pressed", "true");
    expect(rmb).toHaveAttribute("data-pressed", "true");
    expect(mmb).toHaveAttribute("data-pressed", "true");

    // Release only RMB -> LMB and MMB remain pressed
    act(() => {
      window.dispatchEvent(new MouseEvent("mouseup", { button: 2, bubbles: true }));
    });
    expect(rmb).toHaveAttribute("data-pressed", "false");
    expect(lmb).toHaveAttribute("data-pressed", "true");
    expect(mmb).toHaveAttribute("data-pressed", "true");

    // Window blur clears all remaining held buttons
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    expect(lmb).toHaveAttribute("data-pressed", "false");
    expect(rmb).toHaveAttribute("data-pressed", "false");
    expect(mmb).toHaveAttribute("data-pressed", "false");
  });

  it("cancels active KeyCaptureModal when clicking Titlebar Close and never sticks on macro_step mouse binding", async () => {
    let capturedCb: ((b: import("../types/cadence").HotkeyBinding) => void) | null = null;
    vi.spyOn(bridge, "onCapturedBinding").mockImplementation(async (cb) => {
      capturedCb = cb;
      return () => {};
    });
    const cancelSpy = vi.spyOn(bridge, "cancelCapture").mockResolvedValue();
    const closeSpy = vi.spyOn(bridge, "closeMain").mockResolvedValue();

    await renderMainReady();

    // Open hotkey capture modal and click Titlebar Close directly
    fireEvent.click(screen.getByRole("button", { name: "F6" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(cancelSpy).toHaveBeenCalled();
    expect(closeSpy).toHaveBeenCalled();

    // Simulate stale mouse-button binding emitted while capturing a macro_step key
    fireEvent.click(screen.getByRole("button", { name: "Macro" }));
    const quick = screen.getByLabelText("Quick key sequence");
    fireEvent.keyDown(quick, { key: "e", code: "KeyE" });
    const stepKeyBtn = screen.getByRole("button", { name: "E" });
    fireEvent.click(stepKeyBtn);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    act(() => {
      capturedCb?.({
        vk: 0x05,
        label: "M4",
        ctrl: false,
        alt: false,
        shift: false,
        is_mouse: true,
      });
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("ignores titlebar clicks for 3D mouse hold preview while still animating workspace clicks", async () => {
    await renderMainReady();

    const lmb = screen.getByRole("button", { name: "Left Mouse Button" });
    const closeBtn = screen.getByRole("button", { name: "Close" });
    vi.spyOn(bridge, "closeMain").mockResolvedValue();

    // Clicking inside Titlebar must NOT depress the 3D mouse button
    fireEvent.mouseDown(closeBtn, { button: 0 });
    expect(lmb).toHaveAttribute("data-pressed", "false");
    fireEvent.mouseUp(closeBtn, { button: 0 });

    // Workspace blank area click DOES depress the 3D mouse button and releases cleanly
    const workspace = document.querySelector(".workspace")!;
    fireEvent.mouseDown(workspace, { button: 0 });
    expect(lmb).toHaveAttribute("data-pressed", "true");
    fireEvent.mouseUp(workspace, { button: 0 });
    expect(lmb).toHaveAttribute("data-pressed", "false");
  });

  it("unsubscribes HudOverlay listeners resolved after early unmount", async () => {
    const unsubTelemetry = vi.fn();
    const unsubStore = vi.fn();
    let resolveTelemetry: ((fn: () => void) => void) | null = null;
    let resolveStore: ((fn: () => void) => void) | null = null;
    let resolveState: ((s: import("../types/cadence").FullAppState) => void) | null = null;

    vi.spyOn(bridge, "getState").mockImplementation(
      () =>
        new Promise((res) => {
          resolveState = res;
        })
    );
    vi.spyOn(bridge, "onTelemetry").mockImplementation(
      () =>
        new Promise((res) => {
          resolveTelemetry = res;
        })
    );
    vi.spyOn(bridge, "onStoreUpdated").mockImplementation(
      () =>
        new Promise((res) => {
          resolveStore = res;
        })
    );

    const hud = render(<HudOverlay />);
    await act(async () => {
      resolveState?.({
        store: createDefaultStore(),
        telemetry: createDefaultTelemetry(),
        version: "0.5.1",
      });
      await Promise.resolve();
    });
    hud.unmount();

    await act(async () => {
      resolveTelemetry?.(unsubTelemetry);
      resolveStore?.(unsubStore);
      await Promise.resolve();
    });

    expect(unsubTelemetry).toHaveBeenCalledTimes(1);
    expect(unsubStore).toHaveBeenCalledTimes(1);
  });

  it("keeps browser-mode importProfile safe when given invalid JSON", async () => {
    const origEnv = Object.getOwnPropertyDescriptor(window, "__TAURI_INTERNALS__");
    if (origEnv) {
      delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    }
    await expect(bridge.importProfile("{ invalid json")).rejects.toThrow();
    if (origEnv) {
      Object.defineProperty(window, "__TAURI_INTERNALS__", origEnv);
    }
  });
});
