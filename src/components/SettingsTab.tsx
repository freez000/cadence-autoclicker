import { memo, type CSSProperties, useEffect, useMemo, useState } from "react";
import {
  AppWindow,
  CircleAlert,
  Command,
  Download,
  Layers,
  Monitor,
  MoveDownLeft,
  MoveDownRight,
  MoveUpLeft,
  MoveUpRight,
  PictureInPicture2,
  Plus,
  RefreshCw,
  SlidersHorizontal,
  Trash2,
  Upload,
} from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import { useKeyboardVisualState, useMouseVisualState } from "../lib/inputVisualStore";
import type {
  AnimPreset,
  AppConfigStore,
  HudCorner,
  MouseButtonKind,
  WindowEntry,
} from "../types/cadence";
import { JsonCodeEditor } from "./ui/JsonCodeEditor";
import { MonoSelect } from "./ui/MonoSelect";
import { MonoSlider } from "./ui/MonoSlider";
import { ToggleSwitch } from "./ui/ToggleSwitch";

type SettingsSection = "profiles" | "hotkeys" | "target" | "hud" | "motion" | "system";

interface SettingsTabProps {
  store: AppConfigStore;
  windows: WindowEntry[];
  version: string;
  onUpdateStore: (next: AppConfigStore) => void;
  onUpdateStoreDebounced?: (next: AppConfigStore) => void;
  onRefreshWindows: () => void;
  onCreateProfile: () => void;
  onDuplicateProfile: (id: string) => void;
  onDeleteProfile: (id: string) => void;
  onExportProfile: (id: string) => Promise<string>;
  onImportProfile: (json: string) => Promise<void>;
  onExportProfileFile: (id: string) => Promise<string | null>;
  onImportProfileFile: () => Promise<string | null>;
  onStartCaptureSlot: (slot: string) => void;
  onTestPulse: (kind: "mouse" | "key", code: string, vk: number | null) => void;
  pressedButton?: MouseButtonKind | null;
  pressedButtons?: readonly MouseButtonKind[];
  pressedVk?: number | null;
  pressedVks?: readonly number[];
  strings: I18nStrings;
}

const MotionPreviewWell = memo(function MotionPreviewWell({
  animPreset,
  stageStyle,
  pressedButton,
  pressedButtons,
  pressedVk,
  pressedVks,
  onTestPulse,
}: {
  animPreset: AnimPreset;
  stageStyle: CSSProperties;
  pressedButton?: MouseButtonKind | null;
  pressedButtons?: readonly MouseButtonKind[];
  pressedVk?: number | null;
  pressedVks?: readonly number[];
  onTestPulse: (kind: "mouse" | "key", code: string, vk: number | null) => void;
}) {
  const liveMouse = useMouseVisualState();
  const liveKeys = useKeyboardVisualState();
  const isKeyDown = (vk: number) =>
    pressedVk === vk ||
    Boolean(pressedVks?.includes(vk)) ||
    liveKeys.pulsedVk === vk ||
    liveKeys.heldVks.includes(vk);
  const isLeftDown =
    pressedButton === "left" ||
    Boolean(pressedButtons?.includes("left")) ||
    liveMouse.pulsedButton === "left" ||
    liveMouse.heldButtons.includes("left");

  return (
    <div
      className="preview-well stage-3d"
      data-anim-preset={animPreset}
      style={stageStyle}
    >
      <div className="mini-key-row">
        {[
          { vk: 0x41, label: "A" },
          { vk: 0x53, label: "S" },
          { vk: 0x44, label: "D" },
        ].map((k) => (
          <button
            key={k.vk}
            type="button"
            className="key-well"
            data-pressed={isKeyDown(k.vk)}
            onClick={() => onTestPulse("key", k.label, k.vk)}
          >
            <span className="key-skirt" aria-hidden="true" />
            <span className="key-face">
              <span className="key-crown">
                <span className="key-legend">{k.label}</span>
              </span>
            </span>
          </button>
        ))}
      </div>

      <button
        type="button"
        className="key-well"
        style={{ width: 76, height: 38 }}
        data-pressed={isLeftDown}
        onClick={() => onTestPulse("mouse", "left", null)}
      >
        <span className="key-skirt" aria-hidden="true" />
        <span className="key-face">
          <span className="key-crown">
            <span className="key-legend">LMB</span>
          </span>
        </span>
      </button>
    </div>
  );
});

export function SettingsTab({
  store,
  windows,
  version,
  onUpdateStore,
  onUpdateStoreDebounced,
  onRefreshWindows,
  onCreateProfile,
  onDuplicateProfile,
  onDeleteProfile,
  onExportProfile,
  onImportProfile,
  onExportProfileFile,
  onImportProfileFile,
  onStartCaptureSlot,
  onTestPulse,
  pressedButton,
  pressedButtons,
  pressedVk,
  pressedVks,
  strings,
}: SettingsTabProps) {
  const [section, setSection] = useState<SettingsSection>("motion");
  const activeProfile =
    store.profiles.find((p) => p.id === store.active_profile_id) ?? store.profiles[0];
  const activeProfileJson = useMemo(
    () => (section === "profiles" ? JSON.stringify(activeProfile, null, 2) : ""),
    [activeProfile, section]
  );
  const [jsonBuffer, setJsonBuffer] = useState<string>(activeProfileJson);
  const [jsonDirty, setJsonDirty] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);
  const [fileStatus, setFileStatus] = useState<string | null>(null);

  useEffect(() => {
    setJsonDirty(false);
    setJsonBuffer(activeProfileJson);
    setImportError(null);
  }, [activeProfile.id, section]);

  useEffect(() => {
    if (!jsonDirty && section === "profiles") {
      setJsonBuffer(activeProfileJson);
    }
  }, [activeProfileJson, jsonDirty, section]);

  function updateUi(patch: Partial<AppConfigStore["ui"]>) {
    onUpdateStore({ ...store, ui: { ...store.ui, ...patch } });
  }

  function updateUiDebounced(patch: Partial<AppConfigStore["ui"]>) {
    const emit = onUpdateStoreDebounced ?? onUpdateStore;
    emit({ ...store, ui: { ...store.ui, ...patch } });
  }

  function updateHud(patch: Partial<AppConfigStore["ui"]["hud"]>) {
    updateUi({ hud: { ...store.ui.hud, ...patch } });
  }

  function updateTarget(patch: Partial<typeof activeProfile.target_window>) {
    const profiles = store.profiles.map((p) =>
      p.id === activeProfile.id
        ? { ...p, target_window: { ...p.target_window, ...patch } }
        : p
    );
    onUpdateStore({ ...store, profiles });
  }

  const navItems: Array<{ id: SettingsSection; label: string; icon: typeof Layers }> = [
    { id: "profiles", label: strings.profiles, icon: Layers },
    { id: "hotkeys", label: strings.hotkey, icon: Command },
    { id: "target", label: strings.targetWindow, icon: AppWindow },
    { id: "hud", label: strings.hudSection, icon: PictureInPicture2 },
    { id: "motion", label: strings.animSection, icon: SlidersHorizontal },
    { id: "system", label: strings.systemSection, icon: Monitor },
  ];

  const presets: Array<{ id: AnimPreset; name: string; desc: string }> = [
    { id: "mechanical", name: strings.presetMechanical, desc: strings.presetMechanicalDesc },
    { id: "pulse", name: strings.presetPulse, desc: strings.presetPulseDesc },
    { id: "flat", name: strings.presetFlat, desc: strings.presetFlatDesc },
    { id: "off", name: strings.presetOff, desc: strings.presetOffDesc },
  ];

  const corners: Array<{ id: HudCorner; label: string; icon: typeof MoveUpRight }> = [
    { id: "top_left", label: strings.topLeft, icon: MoveUpLeft },
    { id: "top_right", label: strings.topRight, icon: MoveUpRight },
    { id: "bottom_left", label: strings.bottomLeft, icon: MoveDownLeft },
    { id: "bottom_right", label: strings.bottomRight, icon: MoveDownRight },
  ];

  const stageStyle = {
    "--anim-intensity": String(store.ui.anim_intensity),
    "--anim-speed": String(store.ui.anim_speed),
  } as CSSProperties;

  return (
    <div className="settings-layout">
      <nav className="settings-rail" aria-label="Settings sections">
        {navItems.map((item) => {
          const Icon = item.icon;
          return (
            <button
              key={item.id}
              type="button"
              className="settings-rail-btn"
              data-active={section === item.id}
              onClick={() => {
                setSection(item.id);
                if (item.id === "target") onRefreshWindows();
              }}
            >
              <Icon size={14} strokeWidth={1.75} />
              <span>{item.label}</span>
            </button>
          );
        })}
      </nav>

      <section
        className={`settings-sheet ${section === "profiles" ? "settings-sheet--fill" : ""}`}
      >
        <div
          className={`settings-sheet-inner ${
            section === "profiles" ? "settings-sheet-inner--fill" : ""
          }`}
        >
          {section === "profiles" && (
            <>
              <div className="row" style={{ flexShrink: 0 }}>
                <h2 className="section-title">{strings.profiles}</h2>
                <button type="button" className="btn btn-sm" onClick={onCreateProfile}>
                  <Plus size={12} strokeWidth={1.75} />
                  <span>{strings.newProfile}</span>
                </button>
              </div>
              <div className="profiles-cards-scroll">
                {store.profiles.map((p) => {
                  const isActive = p.id === store.active_profile_id;
                  return (
                    <div key={p.id} className="profile-card" data-active={isActive}>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontWeight: 500, color: "var(--ink-peak)" }}>{p.name}</div>
                        <div className="telemetry-sub">
                          {p.mouse.cps} CPS / {p.keyboard.target_label} / {p.macro_config.macros.length} macros
                        </div>
                      </div>
                      <div className="row-inline" style={{ flexShrink: 0 }}>
                        {isActive ? (
                          <span className="profile-active-badge" data-testid="profile-active-badge">
                            <span className="profile-active-dot" aria-hidden="true" />
                            {strings.active}
                          </span>
                        ) : (
                          <button
                            type="button"
                            className="btn btn-sm"
                            onClick={() => onUpdateStore({ ...store, active_profile_id: p.id })}
                          >
                            Load
                          </button>
                        )}
                        <button
                          type="button"
                          className="icon-btn"
                          onClick={() => onDuplicateProfile(p.id)}
                          aria-label={strings.duplicate}
                        >
                          <Layers size={13} strokeWidth={1.75} />
                        </button>
                        <button
                          type="button"
                          className="icon-btn"
                          aria-label={strings.exportJson}
                          onClick={async () => {
                            setJsonBuffer(await onExportProfile(p.id));
                            setJsonDirty(true);
                            setImportError(null);
                          }}
                        >
                          <Download size={13} strokeWidth={1.75} />
                        </button>
                        {store.profiles.length > 1 && (
                          <button
                            type="button"
                            className="icon-btn icon-btn--danger"
                            aria-label={strings.delete}
                            onClick={() => onDeleteProfile(p.id)}
                          >
                            <Trash2 size={13} strokeWidth={1.75} />
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
              <div className="section-block json-panel-fill">
                <div className="row" style={{ flexShrink: 0 }}>
                  <span className="section-title">
                    {strings.importJson} / {strings.exportJson}
                  </span>
                  {fileStatus && (
                    <span className="telemetry-sub" style={{ color: "#86efac", fontSize: 11 }}>
                      {fileStatus}
                    </span>
                  )}
                </div>
                <JsonCodeEditor
                  ariaLabel="Profile JSON editor"
                  placeholder={strings.importPlaceholder}
                  value={jsonBuffer}
                  onChange={(val) => {
                    setJsonDirty(true);
                    setJsonBuffer(val);
                  }}
                />
                {importError && (
                  <p className="section-hint" style={{ color: "var(--accent-red)", flexShrink: 0 }}>
                    {importError}
                  </p>
                )}
                <div className="row-inline" style={{ flexShrink: 0, flexWrap: "wrap", gap: 6 }}>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={async () => {
                      try {
                        setImportError(null);
                        setFileStatus(null);
                        await onImportProfile(jsonBuffer);
                        setJsonDirty(false);
                      } catch (err) {
                        setImportError(String(err));
                      }
                    }}
                  >
                    <Upload size={12} strokeWidth={1.75} />
                    <span>{strings.importJson}</span>
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={async () => {
                      try {
                        setImportError(null);
                        const name = await onImportProfileFile();
                        if (name) {
                          setJsonDirty(false);
                          setFileStatus(`${strings.importedFile}: ${name}`);
                        }
                      } catch (err) {
                        setImportError(String(err));
                      }
                    }}
                  >
                    <Upload size={12} strokeWidth={1.75} />
                    <span>{strings.importFile}</span>
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={async () => {
                      try {
                        setImportError(null);
                        const name = await onExportProfileFile(activeProfile.id);
                        if (name) setFileStatus(`${strings.exportedFile}: ${name}`);
                      } catch (err) {
                        setImportError(String(err));
                      }
                    }}
                  >
                    <Download size={12} strokeWidth={1.75} />
                    <span>{strings.exportFile}</span>
                  </button>
                  {jsonDirty && (
                    <button
                      type="button"
                      className="btn btn-sm btn-ghost"
                      onClick={() => {
                        setJsonDirty(false);
                        setJsonBuffer(activeProfileJson);
                        setImportError(null);
                      }}
                    >
                      <span>{strings.resetJson}</span>
                    </button>
                  )}
                </div>
              </div>
            </>
          )}

          {section === "hotkeys" &&
            (() => {
              const items = [
                { slot: "mouse", label: strings.tabMouse, binding: activeProfile.mouse.hotkey },
                {
                  slot: "keyboard",
                  label: strings.tabKeyboard,
                  binding: activeProfile.keyboard.hotkey,
                },
                {
                  slot: "macro_play",
                  label: `${strings.tabMacro} - ${strings.playHotkey}`,
                  binding: activeProfile.macro_config.play_hotkey,
                },
                {
                  slot: "macro_record",
                  label: `${strings.tabMacro} - ${strings.recordHotkey}`,
                  binding: activeProfile.macro_config.record_hotkey,
                },
                { slot: "panic", label: strings.panicStop, binding: store.ui.panic_hotkey },
              ];
              return (
                <>
                  <h2 className="section-title">{strings.hotkey}</h2>
                  <div className="section-block">
                    {items.map((item) => {
                      const conflict = item.binding
                        ? items.find(
                            (other) =>
                              other.slot !== item.slot &&
                              other.binding !== null &&
                              other.binding.vk === item.binding!.vk &&
                              other.binding.ctrl === item.binding!.ctrl &&
                              other.binding.alt === item.binding!.alt &&
                              other.binding.shift === item.binding!.shift &&
                              other.binding.is_mouse === item.binding!.is_mouse
                          )
                        : undefined;
                      return (
                        <div key={item.slot} className="row">
                          <span className="row-inline">
                            <span>{item.label}</span>
                            {conflict && (
                              <span
                                className="row-inline"
                                style={{ fontSize: 10.5, color: "var(--ink-peak)" }}
                              >
                                <CircleAlert size={12} strokeWidth={1.75} />
                                <span>
                                  {strings.conflictWarn}: {conflict.label}
                                </span>
                              </span>
                            )}
                          </span>
                          <button
                            type="button"
                            className="keycap-pill"
                            onClick={() => onStartCaptureSlot(item.slot)}
                          >
                            {item.binding?.label ?? "--"}
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </>
              );
            })()}

          {section === "target" && (
            <>
              <div className="row">
                <h2 className="section-title">{strings.targetWindow}</h2>
                <button type="button" className="btn btn-sm" onClick={onRefreshWindows}>
                  <RefreshCw size={12} strokeWidth={1.75} />
                  <span>{strings.refresh}</span>
                </button>
              </div>
              <ToggleSwitch
                checked={activeProfile.target_window.enabled}
                onChange={(enabled) => updateTarget({ enabled })}
                label={strings.enableTargetLock}
              />
              <ToggleSwitch
                checked={activeProfile.target_window.pause_on_focus_loss}
                onChange={(pause_on_focus_loss) => updateTarget({ pause_on_focus_loss })}
                label={strings.pauseOnLostFocus}
              />
              <div className="section-block">
                <MonoSelect
                  ariaLabel={strings.targetWindow}
                  disabled={!activeProfile.target_window.enabled}
                  value={activeProfile.target_window.hwnd ? String(activeProfile.target_window.hwnd) : ""}
                  options={[
                    { value: "", label: strings.allWindows },
                    ...windows.map((w) => ({
                      value: String(w.hwnd),
                      label: w.title,
                      sublabel: w.process_name || undefined,
                    })),
                  ]}
                  onChange={(val) => {
                    const hwnd = val ? Number(val) : null;
                    const found = windows.find((w) => w.hwnd === hwnd);
                    updateTarget({
                      hwnd,
                      process_name: found?.process_name ?? null,
                      title_contains: found?.title ?? null,
                    });
                  }}
                />
              </div>
            </>
          )}

          {section === "hud" && (
            <>
              <h2 className="section-title">{strings.hudSection}</h2>
              <ToggleSwitch
                checked={store.ui.hud.visible}
                onChange={(visible) => updateHud({ visible })}
                label={strings.showHud}
              />
              <ToggleSwitch
                checked={store.ui.hud.click_through}
                onChange={(click_through) => updateHud({ click_through })}
                label={strings.clickThrough}
              />

              <div className="section-block">
                <span className="section-hint">{strings.hudCorner}</span>
                <div className="corner-grid">
                  {corners.map((c) => {
                    const Icon = c.icon;
                    return (
                      <button
                        key={c.id}
                        type="button"
                        className={`btn btn-sm ${
                          store.ui.hud.corner === c.id ? "btn-inverted" : ""
                        }`}
                        onClick={() => updateHud({ corner: c.id })}
                      >
                        <Icon size={12} strokeWidth={1.75} />
                        <span>{c.label}</span>
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className="section-block">
                <span className="section-hint">{strings.hudFields}</span>
                <ToggleSwitch
                  checked={store.ui.hud.show_rate}
                  onChange={(show_rate) => updateHud({ show_rate })}
                  label={strings.showRate}
                />
                <ToggleSwitch
                  checked={store.ui.hud.show_count}
                  onChange={(show_count) => updateHud({ show_count })}
                  label={strings.showCount}
                />
                <ToggleSwitch
                  checked={store.ui.hud.show_target}
                  onChange={(show_target) => updateHud({ show_target })}
                  label={strings.showTarget}
                />
              </div>
            </>
          )}

          {section === "motion" && (
            <>
              <div>
                <h2 className="section-title">{strings.animSection}</h2>
                <p className="section-hint">{strings.animDesc}</p>
              </div>

              <div className="section-block">
                <ToggleSwitch
                  checked={store.ui.show_3d_keyboard}
                  onChange={(show_3d_keyboard) => updateUi({ show_3d_keyboard })}
                  label={strings.show3dKeyboard}
                />
                <ToggleSwitch
                  checked={store.ui.show_3d_mouse}
                  onChange={(show_3d_mouse) => updateUi({ show_3d_mouse })}
                  label={strings.show3dMouse}
                />
                <ToggleSwitch
                  checked={store.ui.live_gui_preview}
                  onChange={(live_gui_preview) => updateUi({ live_gui_preview })}
                  label={strings.liveGuiPreview}
                />
              </div>

              <MotionPreviewWell
                animPreset={store.ui.anim_preset}
                stageStyle={stageStyle}
                pressedButton={pressedButton}
                pressedButtons={pressedButtons}
                pressedVk={pressedVk}
                pressedVks={pressedVks}
                onTestPulse={onTestPulse}
              />

              <div className="section-block">
                <span className="section-hint">{strings.animPreset}</span>
                <div className="preset-grid">
                  {presets.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      className="preset-card"
                      data-active={store.ui.anim_preset === p.id}
                      onClick={() => updateUi({ anim_preset: p.id })}
                    >
                      <span style={{ fontWeight: 600, color: "var(--ink-peak)", fontSize: 12 }}>
                        {p.name}
                      </span>
                      <span className="section-hint">{p.desc}</span>
                    </button>
                  ))}
                </div>
              </div>

              <div className="section-block">
                <div className="row">
                  <span className="section-hint">{strings.animDepth}</span>
                  <span className="telemetry-sub">
                    {Math.round(store.ui.anim_intensity * 100)}%
                  </span>
                </div>
                <MonoSlider
                  ariaLabel={strings.animDepth}
                  min={0}
                  max={1.5}
                  step={0.1}
                  disabled={store.ui.anim_preset === "off" || store.ui.anim_preset === "flat"}
                  value={store.ui.anim_intensity}
                  onChange={(anim_intensity) => updateUiDebounced({ anim_intensity })}
                />

                <div className="row">
                  <span className="section-hint">{strings.animSpeed}</span>
                  <span className="telemetry-sub">{store.ui.anim_speed.toFixed(1)}x</span>
                </div>
                <MonoSlider
                  ariaLabel={strings.animSpeed}
                  min={0.5}
                  max={2.0}
                  step={0.1}
                  disabled={store.ui.anim_preset === "off"}
                  value={store.ui.anim_speed}
                  onChange={(anim_speed) => updateUiDebounced({ anim_speed })}
                />
              </div>
            </>
          )}

          {section === "system" && (
            <>
              <h2 className="section-title">{strings.systemSection}</h2>
              <ToggleSwitch
                checked={store.ui.always_on_top}
                onChange={(always_on_top) => updateUi({ always_on_top })}
                label={strings.alwaysOnTop}
              />
              <ToggleSwitch
                checked={store.ui.minimize_to_tray}
                onChange={(minimize_to_tray) => updateUi({ minimize_to_tray })}
                label={strings.minimizeToTray}
              />
              <div className="row">
                <span className="section-hint">{strings.language}</span>
                <div className="segmented">
                  {(["fr", "en"] as const).map((lang) => (
                    <button
                      key={lang}
                      type="button"
                      className="seg-btn"
                      data-active={store.ui.language === lang}
                      onClick={() => updateUi({ language: lang })}
                    >
                      {lang.toUpperCase()}
                    </button>
                  ))}
                </div>
              </div>
              <div className="section-block">
                <span className="section-hint">Cadence</span>
                <span className="telemetry-sub">v{version}</span>
              </div>
            </>
          )}
        </div>
      </section>
    </div>
  );
}
