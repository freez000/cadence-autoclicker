export type MouseButtonKind = "left" | "right" | "middle";
export type ClickKind = "single" | "double" | "hold";
export type FixedClickMode = "background" | "snap_return" | "standard";
export type TriggerMode = "toggle" | "hold";
export type RateMode = "cps" | "interval_ms";
export type KeyPressMode = "tap" | "hold";
export type AnimPreset = "mechanical" | "pulse" | "flat" | "off";
export type HudCorner = "top_right" | "top_left" | "bottom_right" | "bottom_left" | "custom";
export type ModuleKind = "mouse" | "keyboard" | "macro";
export type TabId = "mouse" | "keyboard" | "macro" | "settings";

export type PositionMode =
  | { mode: "follow_cursor" }
  | { mode: "fixed"; x: number; y: number };

export type StopCondition =
  | { kind: "unlimited" }
  | { kind: "click_count"; value: number }
  | { kind: "duration_secs"; value: number };

export interface HotkeyBinding {
  vk: number;
  label: string;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  is_mouse: boolean;
}

export interface MouseConfig {
  button: MouseButtonKind;
  click_kind: ClickKind;
  rate_mode: RateMode;
  cps: number;
  interval_ms: number;
  jitter_enabled: boolean;
  jitter_ms: number;
  position_mode: PositionMode;
  fixed_click_mode: FixedClickMode;
  show_fixed_reticle: boolean;
  trigger_mode: TriggerMode;
  stop_condition: StopCondition;
  hotkey: HotkeyBinding | null;
}

export interface KeyboardConfig {
  target_vk: number;
  target_label: string;
  press_mode: KeyPressMode;
  dwell_ms: number;
  rate_mode: RateMode;
  kps: number;
  interval_ms: number;
  jitter_enabled: boolean;
  jitter_ms: number;
  trigger_mode: TriggerMode;
  stop_condition: StopCondition;
  hotkey: HotkeyBinding | null;
}

export interface MousePathPoint {
  x: number;
  y: number;
  dt_ms: number;
}

export type MacroStep =
  | {
      type: "mouse_click";
      id: string;
      button: MouseButtonKind;
      click_kind: ClickKind;
      x: number | null;
      y: number | null;
      repeat: number;
      delay_after_ms: number;
      enabled: boolean;
    }
  | {
      type: "mouse_move";
      id: string;
      x: number;
      y: number;
      delay_after_ms: number;
      enabled: boolean;
    }
  | {
      type: "mouse_path";
      id: string;
      points: MousePathPoint[];
      delay_after_ms: number;
      enabled: boolean;
    }
  | {
      type: "key_tap";
      id: string;
      vk: number;
      label: string;
      dwell_ms: number;
      extended: boolean;
      ctrl: boolean;
      alt: boolean;
      shift: boolean;
      repeat: number;
      delay_after_ms: number;
      enabled: boolean;
    }
  | {
      type: "key_down";
      id: string;
      vk: number;
      label: string;
      extended: boolean;
      delay_after_ms: number;
      enabled: boolean;
    }
  | {
      type: "key_up";
      id: string;
      vk: number;
      label: string;
      extended: boolean;
      delay_after_ms: number;
      enabled: boolean;
    }
  | {
      type: "delay";
      id: string;
      ms: number;
      enabled: boolean;
    }
  | {
      type: "group";
      id: string;
      name: string;
      steps: MacroStep[];
      repeat: number;
      delay_after_ms: number;
      enabled: boolean;
    };

export type MacroRepeatMode =
  | { mode: "once" }
  | { mode: "count"; value: number }
  | { mode: "loop" };

export type MacroReplayTarget = "direct" | "background_window";
export type MacroRecordMode = "live" | "window";

export interface MacroRecordSessionOptions {
  mode: MacroRecordMode;
  target_hwnd: number | null;
  target_label: string | null;
  countdown_secs: number;
  record_delays: boolean;
  record_mouse_moves: boolean;
  append: boolean;
  as_block: boolean;
  active_macro_id?: string;
  block_name_prefix?: string;
}

export interface MacroScript {
  id: string;
  name: string;
  steps: MacroStep[];
  repeat_mode: MacroRepeatMode;
  speed_multiplier: number;
  jitter_enabled: boolean;
  jitter_ms: number;
  default_gap_ms: number;
  replay_target: MacroReplayTarget;
  captured_window_hwnd: number | null;
  captured_window_label: string | null;
}

export interface MacroProfileConfig {
  active_macro_id: string;
  macros: MacroScript[];
  record_delays: boolean;
  record_mouse_moves: boolean;
  record_countdown_secs: number;
  record_append: boolean;
  record_as_block: boolean;
  record_mode: MacroRecordMode;
  play_hotkey: HotkeyBinding | null;
  record_hotkey: HotkeyBinding | null;
  trigger_mode: TriggerMode;
}

export interface TargetWindowConfig {
  enabled: boolean;
  hwnd: number | null;
  process_name: string | null;
  title_contains: string | null;
  pause_on_focus_loss: boolean;
}

export interface HudConfig {
  visible: boolean;
  click_through: boolean;
  corner: HudCorner;
  custom_x: number | null;
  custom_y: number | null;
  show_rate: boolean;
  show_count: boolean;
  show_target: boolean;
}

export interface UiSettings {
  anim_preset: AnimPreset;
  anim_intensity: number;
  anim_speed: number;
  show_3d_keyboard: boolean;
  show_3d_mouse: boolean;
  live_gui_preview: boolean;
  always_on_top: boolean;
  minimize_to_tray: boolean;
  language: "fr" | "en";
  hud: HudConfig;
  panic_hotkey: HotkeyBinding | null;
}

export interface Profile {
  id: string;
  name: string;
  mouse: MouseConfig;
  keyboard: KeyboardConfig;
  macro_config: MacroProfileConfig;
  target_window: TargetWindowConfig;
}

export interface AppConfigStore {
  version: number;
  active_profile_id: string;
  profiles: Profile[];
  ui: UiSettings;
}

export type GuardStatus =
  | "clear"
  | "own_app_focused"
  | "cursor_over_gui"
  | "fixed_point_over_gui"
  | "target_window_lost"
  | "target_window_minimized"
  | "blocked_uipi";

export type CaptureRequest =
  | { mode: "none" }
  | { mode: "hotkey"; slot: string }
  | { mode: "target_key" }
  | { mode: "pick_point" };

export interface WindowEntry {
  hwnd: number;
  pid: number;
  title: string;
  process_name: string;
}

export interface TelemetrySnapshot {
  mouse_running: boolean;
  keyboard_running: boolean;
  macro_running: boolean;
  macro_recording: boolean;
  record_countdown_secs: number | null;
  record_mode: MacroRecordMode | null;
  macro_step_index: number | null;
  guard: GuardStatus;
  mouse_clicks: number;
  keyboard_presses: number;
  macro_cycles: number;
  effective_mouse_cps: number;
  effective_keyboard_kps: number;
  active_profile_name: string;
  target_window_label: string;
  capture_mode: CaptureRequest;
  uipi_warning: string | null;
}

export interface InputPulse {
  kind: "mouse" | "key";
  code: string;
  vk: number | null;
  pressed?: boolean | null;
}

export interface FullAppState {
  store: AppConfigStore;
  telemetry: TelemetrySnapshot;
  version: string;
}
