import { type CSSProperties, useState } from "react";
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
import type {
  AnimPreset,
  AppConfigStore,
  HudCorner,
  MouseButtonKind,
  WindowEntry,
} from "../types/cadence";

type SettingsSection = "profiles" | "hotkeys" | "target" | "hud" | "motion" | "system";

interface SettingsTabProps {
  store: AppConfigStore;
  windows: WindowEntry[];
  version: string;
  onUpdateStore: (next: AppConfigStore) => void;
  onRefreshWindows: () => void;
  onCreateProfile: () => void;
  onDuplicateProfile: (id: string) => void;
  onDeleteProfile: (id: string) => void;
  onExportProfile: (id: string) => Promise<string>;
  onImportProfile: (json: string) => Promise<void>;
  onStartCaptureSlot: (slot: string) => void;
  onTestPulse: (kind: "mouse" | "key", code: string, vk: number | null) => void;
  pressedButton: MouseButtonKind | null;
  pressedVk: number | null;
  strings: I18nStrings;
}

export function SettingsTab({
  store,
  windows,
  version,
  onUpdateStore,
  onRefreshWindows,
  onCreateProfile,
  onDuplicateProfile,
  onDeleteProfile,
  onExportProfile,
  onImportProfile,
  onStartCaptureSlot,
  onTestPulse,
  pressedButton,
  pressedVk,
  strings,
}: SettingsTabProps) {
  const [section, setSection] = useState<SettingsSection>("motion");
  const [jsonBuffer, setJsonBuffer] = useState("");
  const [importError, setImportError] = useState<string | null>(null);

  const activeProfile =
    store.profiles.find((p) => p.id === store.active_profile_id) ?? store.profiles[0];

  function updateUi(patch: Partial<AppConfigStore["ui"]>) {
    onUpdateStore({ ...store, ui: { ...store.ui, ...patch } });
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

      <section className="settings-sheet">
        <div className="settings-sheet-inner">
          {section === "profiles" && (
            <>
              <div className="row">
                <h2 className="section-title">{strings.profiles}</h2>
                <button type="button" className="btn btn-sm" onClick={onCreateProfile}>
                  <Plus size={12} strokeWidth={1.75} />
                  <span>{strings.newProfile}</span>
                </button>
              </div>
              {store.profiles.map((p) => (
                <div
                  key={p.id}
                  className="row"
                  style={{
                    padding: "8px 10px",
                    border: "1px solid",
                    borderColor:
                      p.id === store.active_profile_id ? "var(--mono-7)" : "var(--border-subtle)",
                    borderRadius: "var(--radius-ctrl)",
                    background: "var(--bg-surface)",
                  }}
                >
                  <div>
                    <div style={{ fontWeight: 500, color: "var(--ink-peak)" }}>{p.name}</div>
                    <div className="telemetry-sub">
                      {p.mouse.cps} CPS / {p.keyboard.target_label} / {p.macro_config.macros.length} macros
                    </div>
                  </div>
                  <div className="row-inline">
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => onUpdateStore({ ...store, active_profile_id: p.id })}
                    >
                      {p.id === store.active_profile_id ? strings.active : "Load"}
                    </button>
                    <button
                      type="button"
                      className="icon-btn"
                      onClick={() => onDuplicateProfile(p.id)}
                      title={strings.duplicate}
                    >
                      <Layers size={13} strokeWidth={1.75} />
                    </button>
                    <button
                      type="button"
                      className="icon-btn"
                      title={strings.exportJson}
                      onClick={async () => {
                        setJsonBuffer(await onExportProfile(p.id));
                        setImportError(null);
                      }}
                    >
                      <Download size={13} strokeWidth={1.75} />
                    </button>
                    {store.profiles.length > 1 && (
                      <button
                        type="button"
                        className="icon-btn"
                        title={strings.delete}
                        onClick={() => onDeleteProfile(p.id)}
                      >
                        <Trash2 size={13} strokeWidth={1.75} />
                      </button>
                    )}
                  </div>
                </div>
              ))}
              <div className="section-block">
                <span className="section-title">{strings.importJson} / {strings.exportJson}</span>
                <textarea
                  className="textarea"
                  placeholder={strings.importPlaceholder}
                  value={jsonBuffer}
                  onChange={(e) => setJsonBuffer(e.target.value)}
                />
                {importError && <p className="section-hint">{importError}</p>}
                <div className="row-inline">
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={async () => {
                      try {
                        setImportError(null);
                        await onImportProfile(jsonBuffer);
                      } catch (err) {
                        setImportError(String(err));
                      }
                    }}
                  >
                    <Upload size={12} strokeWidth={1.75} />
                    <span>{strings.importJson}</span>
                  </button>
                </div>
              </div>
            </>
          )}

          {section === "hotkeys" && (() => {
            const items = [
              {
                slot: "mouse",
                label: `${strings.tabMouse}`,
                binding: activeProfile.mouse.hotkey,
              },
              {
                slot: "keyboard",
                label: `${strings.tabKeyboard}`,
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
              {
                slot: "panic",
                label: strings.panicStop,
                binding: store.ui.panic_hotkey,
              },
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
                              title={`${strings.conflictWarn}: ${conflict.label}`}
                            >
                              <CircleAlert size={12} strokeWidth={1.75} />
                              <span>{strings.conflictWarn}: {conflict.label}</span>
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
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={activeProfile.target_window.enabled}
                  onChange={(e) => updateTarget({ enabled: e.target.checked })}
                />
                <span>{strings.enableTargetLock}</span>
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={activeProfile.target_window.pause_on_focus_loss}
                  onChange={(e) => updateTarget({ pause_on_focus_loss: e.target.checked })}
                />
                <span>{strings.pauseOnLostFocus}</span>
              </label>
              <div className="section-block">
                <select
                  className="select"
                  disabled={!activeProfile.target_window.enabled}
                  value={activeProfile.target_window.hwnd ?? ""}
                  onChange={(e) => {
                    const hwnd = e.target.value ? Number(e.target.value) : null;
                    const found = windows.find((w) => w.hwnd === hwnd);
                    updateTarget({
                      hwnd,
                      process_name: found?.process_name ?? null,
                      title_contains: found?.title ?? null,
                    });
                  }}
                >
                  <option value="">{strings.allWindows}</option>
                  {windows.map((w) => (
                    <option key={w.hwnd} value={w.hwnd}>
                      {w.process_name ? `[${w.process_name}] ` : ""}
                      {w.title}
                    </option>
                  ))}
                </select>
              </div>
            </>
          )}

          {section === "hud" && (
            <>
              <h2 className="section-title">{strings.hudSection}</h2>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={store.ui.hud.visible}
                  onChange={(e) => updateHud({ visible: e.target.checked })}
                />
                <span>{strings.showHud}</span>
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={store.ui.hud.click_through}
                  onChange={(e) => updateHud({ click_through: e.target.checked })}
                />
                <span>{strings.clickThrough}</span>
              </label>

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
                <label className="checkbox-row">
                  <input
                    type="checkbox"
                    checked={store.ui.hud.show_rate}
                    onChange={(e) => updateHud({ show_rate: e.target.checked })}
                  />
                  <span>{strings.showRate}</span>
                </label>
                <label className="checkbox-row">
                  <input
                    type="checkbox"
                    checked={store.ui.hud.show_count}
                    onChange={(e) => updateHud({ show_count: e.target.checked })}
                  />
                  <span>{strings.showCount}</span>
                </label>
                <label className="checkbox-row">
                  <input
                    type="checkbox"
                    checked={store.ui.hud.show_target}
                    onChange={(e) => updateHud({ show_target: e.target.checked })}
                  />
                  <span>{strings.showTarget}</span>
                </label>
              </div>
            </>
          )}

          {section === "motion" && (
            <>
              <div>
                <h2 className="section-title">{strings.animSection}</h2>
                <p className="section-hint">{strings.animDesc}</p>
              </div>

              <div
                className="preview-well stage-3d"
                data-anim-preset={store.ui.anim_preset}
                style={stageStyle}
              >
                <div className="mini-key-row">
                  {[{ vk: 0x41, label: "A" }, { vk: 0x53, label: "S" }, { vk: 0x44, label: "D" }].map(
                    (k) => (
                      <button
                        key={k.vk}
                        type="button"
                        className="key-well"
                        data-pressed={pressedVk === k.vk}
                        onClick={() => onTestPulse("key", k.label, k.vk)}
                      >
                        <span className="key-skirt" aria-hidden="true" />
                        <span className="key-face">
                          <span className="key-crown">
                            <span className="key-legend">{k.label}</span>
                          </span>
                        </span>
                      </button>
                    )
                  )}
                </div>

                <button
                  type="button"
                  className="key-well"
                  style={{ width: 76, height: 40 }}
                  data-pressed={pressedButton === "left"}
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
                <input
                  type="range"
                  className="range"
                  min={0}
                  max={1.5}
                  step={0.1}
                  value={store.ui.anim_intensity}
                  onChange={(e) => updateUi({ anim_intensity: Number(e.target.value) })}
                />

                <div className="row">
                  <span className="section-hint">{strings.animSpeed}</span>
                  <span className="telemetry-sub">{store.ui.anim_speed.toFixed(1)}x</span>
                </div>
                <input
                  type="range"
                  className="range"
                  min={0.5}
                  max={2.0}
                  step={0.1}
                  value={store.ui.anim_speed}
                  onChange={(e) => updateUi({ anim_speed: Number(e.target.value) })}
                />
              </div>
            </>
          )}

          {section === "system" && (
            <>
              <h2 className="section-title">{strings.systemSection}</h2>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={store.ui.always_on_top}
                  onChange={(e) => updateUi({ always_on_top: e.target.checked })}
                />
                <span>{strings.alwaysOnTop}</span>
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={store.ui.minimize_to_tray}
                  onChange={(e) => updateUi({ minimize_to_tray: e.target.checked })}
                />
                <span>{strings.minimizeToTray}</span>
              </label>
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
