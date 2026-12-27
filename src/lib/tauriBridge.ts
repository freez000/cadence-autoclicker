import type {
  AppConfigStore,
  CaptureRequest,
  FullAppState,
  HotkeyBinding,
  HudConfig,
  InputPulse,
  MacroRecordSessionOptions,
  MacroStep,
  ModuleKind,
  Profile,
  TelemetrySnapshot,
  WindowEntry,
} from "../types/cadence";

export function isTauriEnv(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function createDefaultProfile(id: string, name: string): Profile {
  return {
    id,
    name,
    mouse: {
      button: "left",
      click_kind: "single",
      rate_mode: "cps",
      cps: 12,
      interval_ms: 83,
      jitter_enabled: false,
      jitter_ms: 8,
      position_mode: { mode: "follow_cursor" },
      fixed_click_mode: "background",
      show_fixed_reticle: true,
      trigger_mode: "toggle",
      stop_condition: { kind: "unlimited" },
      hotkey: { vk: 0x75, label: "F6", ctrl: false, alt: false, shift: false, is_mouse: false },
    },
    keyboard: {
      target_vk: 0x45,
      target_label: "E",
      press_mode: "tap",
      dwell_ms: 25,
      rate_mode: "cps",
      kps: 8,
      interval_ms: 125,
      jitter_enabled: false,
      jitter_ms: 12,
      trigger_mode: "toggle",
      stop_condition: { kind: "unlimited" },
      hotkey: { vk: 0x76, label: "F7", ctrl: false, alt: false, shift: false, is_mouse: false },
    },
    macro_config: {
      active_macro_id: "macro-1",
      macros: [
        {
          id: "macro-1",
          name: "Sequence 1",
          steps: [],
          repeat_mode: { mode: "once" },
          speed_multiplier: 1.0,
          jitter_enabled: false,
          jitter_ms: 0,
          default_gap_ms: 60,
          replay_target: "direct",
          captured_window_hwnd: null,
          captured_window_label: null,
        },
      ],
      record_delays: true,
      record_mouse_moves: false,
      record_countdown_secs: 0,
      record_append: true,
      record_as_block: true,
      record_mode: "live",
      play_hotkey: { vk: 0x77, label: "F8", ctrl: false, alt: false, shift: false, is_mouse: false },
      record_hotkey: { vk: 0x78, label: "F9", ctrl: false, alt: false, shift: false, is_mouse: false },
      trigger_mode: "toggle",
    },
    target_window: {
      enabled: false,
      hwnd: null,
      process_name: null,
      title_contains: null,
      pause_on_focus_loss: true,
    },
  };
}

export function createDefaultStore(): AppConfigStore {
  return {
    version: 1,
    active_profile_id: "default",
    profiles: [createDefaultProfile("default", "Default")],
    ui: {
      anim_preset: "mechanical",
      anim_intensity: 1.0,
      anim_speed: 1.0,
      show_3d_keyboard: true,
      show_3d_mouse: true,
      live_gui_preview: true,
      always_on_top: false,
      minimize_to_tray: false,
      language: "en",
      hud: {
        visible: false,
        click_through: true,
        corner: "top_right",
        custom_x: null,
        custom_y: null,
        show_rate: true,
        show_count: true,
        show_target: true,
      },
      panic_hotkey: {
        vk: 0x7b,
        label: "F12",
        ctrl: false,
        alt: false,
        shift: false,
        is_mouse: false,
      },
    },
  };
}

export function createDefaultTelemetry(): TelemetrySnapshot {
  return {
    mouse_running: false,
    keyboard_running: false,
    macro_running: false,
    macro_recording: false,
    record_countdown_secs: null,
    record_mode: null,
    macro_step_index: null,
    guard: "clear",
    mouse_clicks: 0,
    keyboard_presses: 0,
    macro_cycles: 0,
    effective_mouse_cps: 0,
    effective_keyboard_kps: 0,
    active_profile_name: "Default",
    target_window_label: "",
    capture_mode: { mode: "none" },
    uipi_warning: null,
  };
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export const bridge = {
  async getState(): Promise<FullAppState> {
    if (!isTauriEnv()) {
      return {
        store: createDefaultStore(),
        telemetry: createDefaultTelemetry(),
        version: "0.5.1",
      };
    }
    return tauriInvoke<FullAppState>("get_state");
  },

  async saveStore(store: AppConfigStore): Promise<AppConfigStore> {
    if (!isTauriEnv()) return store;
    await tauriInvoke<void>("save_store", { store });
    return store;
  },

  async toggleModule(module: ModuleKind): Promise<TelemetrySnapshot> {
    if (!isTauriEnv()) return createDefaultTelemetry();
    return tauriInvoke<TelemetrySnapshot>("toggle_module", { module });
  },

  async stopAll(): Promise<TelemetrySnapshot> {
    if (!isTauriEnv()) return createDefaultTelemetry();
    return tauriInvoke<TelemetrySnapshot>("stop_all");
  },

  async testPulse(kind: "mouse" | "key", code: string, vk: number | null): Promise<void> {
    if (!isTauriEnv()) return;
    await tauriInvoke("test_pulse", { kind, code, vk });
  },

  async startCapture(request: CaptureRequest): Promise<void> {
    if (!isTauriEnv()) return;
    await tauriInvoke("start_capture", { request });
  },

  async cancelCapture(): Promise<void> {
    if (!isTauriEnv()) return;
    await tauriInvoke("cancel_capture");
  },

  async startMacroRecordingSession(options: MacroRecordSessionOptions): Promise<TelemetrySnapshot> {
    if (!isTauriEnv()) return createDefaultTelemetry();
    return tauriInvoke<TelemetrySnapshot>("start_macro_recording_session", { options });
  },

  async cancelMacroCountdown(): Promise<void> {
    if (!isTauriEnv()) return;
    await tauriInvoke("cancel_macro_countdown");
  },

  async stopMacroRecording(): Promise<MacroStep[]> {
    if (!isTauriEnv()) return [];
    return tauriInvoke<MacroStep[]>("stop_macro_recording");
  },

  async listOpenWindows(): Promise<WindowEntry[]> {
    if (!isTauriEnv()) return [];
    return tauriInvoke<WindowEntry[]>("list_open_windows");
  },

  async applyHudSettings(hud: HudConfig): Promise<void> {
    if (!isTauriEnv()) return;
    await tauriInvoke("apply_hud_settings", { hud });
  },

  async saveHudPosition(x: number, y: number): Promise<void> {
    if (!isTauriEnv()) return;
    await tauriInvoke("save_hud_position", { x, y });
  },

  async setAlwaysOnTop(enabled: boolean): Promise<void> {
    if (!isTauriEnv()) return;
    await tauriInvoke("set_always_on_top", { enabled });
  },

  async exportProfile(profileId: string): Promise<string> {
    if (!isTauriEnv()) return "{}";
    return tauriInvoke<string>("export_profile", { profileId });
  },

  async importProfile(json: string): Promise<AppConfigStore> {
    if (!isTauriEnv()) {
      const parsed = JSON.parse(json) as Partial<Profile>;
      if (!parsed || typeof parsed !== "object" || typeof parsed.name !== "string") {
        throw new Error("invalid profile JSON");
      }
      const nextStore = createDefaultStore();
      const id = `profile-${Date.now()}`;
      nextStore.profiles.push({
        ...createDefaultProfile(id, parsed.name),
        ...parsed,
        id,
      });
      nextStore.active_profile_id = id;
      return nextStore;
    }
    return tauriInvoke<AppConfigStore>("import_profile", { json });
  },

  async exportSequenceFile(macroId: string): Promise<string | null> {
    if (!isTauriEnv()) return null;
    return tauriInvoke<string | null>("export_sequence_file", { macroId });
  },

  async importSequenceFile(): Promise<AppConfigStore | null> {
    if (!isTauriEnv()) return null;
    return tauriInvoke<AppConfigStore | null>("import_sequence_file");
  },

  async exportProfileFile(profileId: string): Promise<string | null> {
    if (!isTauriEnv()) return null;
    return tauriInvoke<string | null>("export_profile_file", { profileId });
  },

  async importProfileFile(): Promise<AppConfigStore | null> {
    if (!isTauriEnv()) return null;
    return tauriInvoke<AppConfigStore | null>("import_profile_file");
  },

  async minimizeMain(): Promise<void> {
    if (!isTauriEnv()) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().minimize();
  },

  async closeMain(): Promise<void> {
    if (!isTauriEnv()) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().close();
  },

  async persistCurrentHudPosition(): Promise<void> {
    if (!isTauriEnv()) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const pos = await getCurrentWindow().outerPosition();
    await bridge.saveHudPosition(pos.x, pos.y);
  },

  async startDraggingMain(): Promise<void> {
    if (!isTauriEnv()) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().startDragging();
  },

  async onLiveInput(cb: (pulse: InputPulse) => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<InputPulse>("cadence:live-input", (e) => cb(e.payload));
  },

  async onTelemetry(cb: (snap: TelemetrySnapshot) => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<TelemetrySnapshot>("cadence:telemetry", (e) => cb(e.payload));
  },

  async onPulse(cb: (pulse: InputPulse) => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<InputPulse>("cadence:pulse", (e) => cb(e.payload));
  },

  async onStoreUpdated(cb: (store: AppConfigStore) => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<AppConfigStore>("cadence:store-updated", (e) => cb(e.payload));
  },

  async onCapturedBinding(cb: (b: HotkeyBinding) => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<HotkeyBinding>("cadence:captured-binding", (e) => cb(e.payload));
  },

  async onClearedBinding(cb: (slot: string) => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<string>("cadence:cleared-binding", (e) => cb(e.payload));
  },

  async onCapturedPoint(cb: (pt: { x: number; y: number }) => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<{ x: number; y: number }>("cadence:captured-point", (e) => cb(e.payload));
  },

  async onCaptureCancelled(cb: () => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen("cadence:capture-cancelled", () => cb());
  },

  async onMacroStep(cb: (idx: number | null) => void): Promise<() => void> {
    if (!isTauriEnv()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<number | null>("cadence:macro-step", (e) => cb(e.payload));
  },
};
