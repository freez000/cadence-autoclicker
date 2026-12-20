import { useCallback, useEffect, useRef, useState } from "react";

import { AutoClickerTab } from "./components/AutoClickerTab";
import { GuiGuardBanner } from "./components/GuiGuardBanner";
import { HudOverlay } from "./components/HudOverlay";
import { KeyCaptureModal } from "./components/KeyCaptureModal";
import { KeyboardTab } from "./components/KeyboardTab";
import { MacroTab } from "./components/MacroTab";
import { SettingsTab } from "./components/SettingsTab";
import { StatusFooter } from "./components/StatusFooter";
import { Titlebar } from "./components/Titlebar";
import { t } from "./lib/i18n";
import {
  bridge,
  createDefaultProfile,
  createDefaultStore,
  createDefaultTelemetry,
} from "./lib/tauriBridge";
import type {
  AnimPreset,
  AppConfigStore,
  CaptureRequest,
  HotkeyBinding,
  MouseButtonKind,
  TabId,
  TelemetrySnapshot,
  WindowEntry,
} from "./types/cadence";

function findConflictSlot(
  store: AppConfigStore,
  slot: string,
  binding: HotkeyBinding
): string | null {
  const p =
    store.profiles.find((x) => x.id === store.active_profile_id) ?? store.profiles[0];
  const entries: Array<[string, HotkeyBinding | null]> = [
    ["mouse", p.mouse.hotkey],
    ["keyboard", p.keyboard.hotkey],
    ["macro_play", p.macro_config.play_hotkey],
    ["macro_record", p.macro_config.record_hotkey],
    ["panic", store.ui.panic_hotkey],
  ];
  for (const [name, ex] of entries) {
    if (
      name !== slot &&
      ex &&
      ex.vk === binding.vk &&
      ex.ctrl === binding.ctrl &&
      ex.alt === binding.alt &&
      ex.shift === binding.shift &&
      ex.is_mouse === binding.is_mouse
    ) {
      return name;
    }
  }
  return null;
}

function applyBindingToSlot(
  store: AppConfigStore,
  slot: string,
  binding: HotkeyBinding | null
): AppConfigStore {
  if (slot === "panic") {
    return { ...store, ui: { ...store.ui, panic_hotkey: binding } };
  }
  const profiles = store.profiles.map((p) => {
    if (p.id !== store.active_profile_id) return p;
    if (slot === "mouse") return { ...p, mouse: { ...p.mouse, hotkey: binding } };
    if (slot === "keyboard") return { ...p, keyboard: { ...p.keyboard, hotkey: binding } };
    if (slot === "macro_play") {
      return { ...p, macro_config: { ...p.macro_config, play_hotkey: binding } };
    }
    if (slot === "macro_record") {
      return { ...p, macro_config: { ...p.macro_config, record_hotkey: binding } };
    }
    return p;
  });
  return { ...store, profiles };
}

export default function App() {
  const isHud = typeof window !== "undefined" && window.location.hash === "#hud";
  if (isHud) {
    return <HudOverlay />;
  }
  return <MainWindow />;
}

function MainWindow() {
  const [activeTab, setActiveTab] = useState<TabId>("mouse");
  const [store, setStore] = useState<AppConfigStore>(createDefaultStore);
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot>(createDefaultTelemetry);
  const [version, setVersion] = useState("0.1.0");
  const [windows, setWindows] = useState<WindowEntry[]>([]);
  const [savedFlash, setSavedFlash] = useState(false);
  const [capture, setCapture] = useState<CaptureRequest>({ mode: "none" });
  const [conflictLabel, setConflictLabel] = useState<string | null>(null);
  const [pressedButton, setPressedButton] = useState<MouseButtonKind | null>(null);
  const [pressedVk, setPressedVk] = useState<number | null>(null);

  const storeRef = useRef(store);
  const captureRef = useRef(capture);
  const flashTimer = useRef<number | null>(null);
  const mousePulseTimer = useRef<number | null>(null);
  const keyPulseTimer = useRef<number | null>(null);

  storeRef.current = store;
  captureRef.current = capture;

  const strings = t(store.ui.language);
  const activeProfile =
    store.profiles.find((p) => p.id === store.active_profile_id) ?? store.profiles[0];

  const triggerSaveFlash = useCallback(() => {
    setSavedFlash(true);
    if (flashTimer.current) window.clearTimeout(flashTimer.current);
    flashTimer.current = window.setTimeout(() => setSavedFlash(false), 1200);
  }, []);

  const persistStore = useCallback(
    (next: AppConfigStore) => {
      setStore(next);
      storeRef.current = next;
      void bridge.saveStore(next).then((saved) => {
        if (saved) triggerSaveFlash();
      });
    },
    [triggerSaveFlash]
  );

  const triggerVisualPulse = useCallback((kind: "mouse" | "key", code: string, vk: number | null) => {
    if (kind === "mouse") {
      const btn: MouseButtonKind =
        code === "right" ? "right" : code === "middle" ? "middle" : "left";
      setPressedButton(btn);
      if (mousePulseTimer.current) window.clearTimeout(mousePulseTimer.current);
      mousePulseTimer.current = window.setTimeout(() => setPressedButton(null), 110);
    } else if (vk !== null) {
      setPressedVk(vk);
      if (keyPulseTimer.current) window.clearTimeout(keyPulseTimer.current);
      keyPulseTimer.current = window.setTimeout(() => setPressedVk(null), 110);
    }
  }, []);

  useEffect(() => {
    let unsubs: Array<() => void> = [];

    void (async () => {
      const state = await bridge.getState();
      setStore(state.store);
      storeRef.current = state.store;
      setTelemetry(state.telemetry);
      setVersion(state.version);

      unsubs = await Promise.all([
        bridge.onTelemetry(setTelemetry),
        bridge.onPulse((p) => triggerVisualPulse(p.kind, p.code, p.vk)),
        bridge.onStoreUpdated((next) => {
          setStore(next);
          storeRef.current = next;
        }),
        bridge.onCapturedBinding((binding) => {
          const curCap = captureRef.current;
          const curStore = storeRef.current;
          if (curCap.mode === "hotkey") {
            if (curCap.slot.startsWith("macro_step:")) {
              const stepId = curCap.slot.slice("macro_step:".length);
              const profiles = curStore.profiles.map((p) => {
                if (p.id !== curStore.active_profile_id) return p;
                const macros = p.macro_config.macros.map((m) => {
                  if (m.id !== p.macro_config.active_macro_id) return m;
                  const steps = m.steps.map((s) =>
                    s.id === stepId &&
                    (s.type === "key_tap" || s.type === "key_down" || s.type === "key_up")
                      ? { ...s, vk: binding.vk, label: binding.label }
                      : s
                  );
                  return { ...m, steps };
                });
                return { ...p, macro_config: { ...p.macro_config, macros } };
              });
              persistStore({ ...curStore, profiles });
            } else {
              const conflict = findConflictSlot(curStore, curCap.slot, binding);
              setConflictLabel(conflict);
              const next = applyBindingToSlot(curStore, curCap.slot, binding);
              persistStore(next);
            }
          } else if (curCap.mode === "target_key") {
            const profiles = curStore.profiles.map((p) =>
              p.id === curStore.active_profile_id
                ? {
                    ...p,
                    keyboard: {
                      ...p.keyboard,
                      target_vk: binding.vk,
                      target_label: binding.label,
                    },
                  }
                : p
            );
            persistStore({ ...curStore, profiles });
          }
          setCapture({ mode: "none" });
        }),
        bridge.onClearedBinding((slot) => {
          const curStore = storeRef.current;
          persistStore(applyBindingToSlot(curStore, slot, null));
          setCapture({ mode: "none" });
          setConflictLabel(null);
        }),
        bridge.onCapturedPoint((pt) => {
          const curStore = storeRef.current;
          const profiles = curStore.profiles.map((p) =>
            p.id === curStore.active_profile_id
              ? {
                  ...p,
                  mouse: {
                    ...p.mouse,
                    position_mode: { mode: "fixed" as const, x: pt.x, y: pt.y },
                  },
                }
              : p
          );
          persistStore({ ...curStore, profiles });
          setCapture({ mode: "none" });
        }),
        bridge.onCaptureCancelled(() => {
          setCapture({ mode: "none" });
          setConflictLabel(null);
        }),
      ]);
    })();

    return () => {
      unsubs.forEach((fn) => fn());
      if (flashTimer.current) window.clearTimeout(flashTimer.current);
      if (mousePulseTimer.current) window.clearTimeout(mousePulseTimer.current);
      if (keyPulseTimer.current) window.clearTimeout(keyPulseTimer.current);
    };
  }, [persistStore, triggerVisualPulse]);

  const startCapture = useCallback((req: CaptureRequest) => {
    setConflictLabel(null);
    setCapture(req);
    void bridge.startCapture(req);
  }, []);

  const cancelCapture = useCallback(() => {
    setCapture({ mode: "none" });
    setConflictLabel(null);
    void bridge.cancelCapture();
  }, []);

  const clearCurrentCapture = useCallback(() => {
    if (captureRef.current.mode === "hotkey") {
      persistStore(applyBindingToSlot(storeRef.current, captureRef.current.slot, null));
    }
    cancelCapture();
  }, [cancelCapture, persistStore]);

  const updateActiveProfile = useCallback(
    (updater: (p: typeof activeProfile) => typeof activeProfile) => {
      const profiles = store.profiles.map((p) =>
        p.id === activeProfile.id ? updater(p) : p
      );
      persistStore({ ...store, profiles });
    },
    [activeProfile, persistStore, store]
  );

  const createProfile = useCallback(() => {
    const id = `profile-${Date.now()}`;
    const name = `Profile ${store.profiles.length + 1}`;
    const next = createDefaultProfile(id, name);
    persistStore({
      ...store,
      active_profile_id: id,
      profiles: [...store.profiles, next],
    });
  }, [persistStore, store]);

  const renameProfile = useCallback(
    (id: string, name: string) => {
      persistStore({
        ...store,
        profiles: store.profiles.map((p) => (p.id === id ? { ...p, name } : p)),
      });
    },
    [persistStore, store]
  );

  const duplicateProfile = useCallback(
    (id: string) => {
      const src = store.profiles.find((p) => p.id === id);
      if (!src) return;
      const copyId = `profile-${Date.now()}`;
      const copy = {
        ...JSON.parse(JSON.stringify(src)),
        id: copyId,
        name: `${src.name} (copy)`,
      };
      persistStore({
        ...store,
        active_profile_id: copyId,
        profiles: [...store.profiles, copy],
      });
    },
    [persistStore, store]
  );

  const deleteProfile = useCallback(
    (id: string) => {
      if (store.profiles.length <= 1) return;
      const rest = store.profiles.filter((p) => p.id !== id);
      const nextActive =
        store.active_profile_id === id ? rest[0].id : store.active_profile_id;
      persistStore({ ...store, active_profile_id: nextActive, profiles: rest });
    },
    [persistStore, store]
  );

  const changePreset = useCallback(
    (preset: AnimPreset) => {
      persistStore({ ...store, ui: { ...store.ui, anim_preset: preset } });
    },
    [persistStore, store]
  );

  const refreshWindows = useCallback(() => {
    void bridge.listOpenWindows().then(setWindows);
  }, []);

  return (
    <div className="app-shell">
      <Titlebar
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        profiles={store.profiles}
        activeProfileId={store.active_profile_id}
        onSwitchProfile={(id) => persistStore({ ...store, active_profile_id: id })}
        onCreateProfile={createProfile}
        onRenameProfile={renameProfile}
        onDuplicateProfile={duplicateProfile}
        onDeleteProfile={deleteProfile}
        savedFlash={savedFlash}
        alwaysOnTop={store.ui.always_on_top}
        onToggleAlwaysOnTop={() => {
          const next = !store.ui.always_on_top;
          setStore((s) => ({ ...s, ui: { ...s.ui, always_on_top: next } }));
          void bridge.setAlwaysOnTop(next);
        }}
        hudVisible={store.ui.hud.visible}
        onToggleHud={() => {
          const hud = { ...store.ui.hud, visible: !store.ui.hud.visible };
          setStore((s) => ({ ...s, ui: { ...s.ui, hud } }));
          void bridge.applyHudSettings(hud);
        }}
        onMinimize={() => void bridge.minimizeMain()}
        onClose={() => void bridge.closeMain()}
        strings={strings}
      />

      <GuiGuardBanner guard={telemetry.guard} strings={strings} />

      <main className="workspace">
        {activeTab === "mouse" && (
          <AutoClickerTab
            config={activeProfile.mouse}
            telemetry={telemetry}
            animPreset={store.ui.anim_preset}
            animIntensity={store.ui.anim_intensity}
            animSpeed={store.ui.anim_speed}
            pressedButton={pressedButton}
            onChange={(mouse) => updateActiveProfile((p) => ({ ...p, mouse }))}
            onChangePreset={changePreset}
            onTestButton={(btn) => {
              triggerVisualPulse("mouse", btn, null);
              void bridge.testPulse("mouse", btn, null);
            }}
            onToggleRun={() => void bridge.toggleModule("mouse").then(setTelemetry)}
            onStartCaptureHotkey={() => startCapture({ mode: "hotkey", slot: "mouse" })}
            onStartPickPoint={() => startCapture({ mode: "pick_point" })}
            strings={strings}
          />
        )}

        {activeTab === "keyboard" && (
          <KeyboardTab
            config={activeProfile.keyboard}
            telemetry={telemetry}
            animPreset={store.ui.anim_preset}
            animIntensity={store.ui.anim_intensity}
            animSpeed={store.ui.anim_speed}
            pressedVk={pressedVk}
            onChange={(keyboard) => updateActiveProfile((p) => ({ ...p, keyboard }))}
            onChangePreset={changePreset}
            onTestKey={(vk, label) => {
              triggerVisualPulse("key", label, vk);
              void bridge.testPulse("key", label, vk);
            }}
            onToggleRun={() => void bridge.toggleModule("keyboard").then(setTelemetry)}
            onStartCaptureTargetKey={() => startCapture({ mode: "target_key" })}
            onStartCaptureHotkey={() => startCapture({ mode: "hotkey", slot: "keyboard" })}
            strings={strings}
          />
        )}

        {activeTab === "macro" && (
          <MacroTab
            config={activeProfile.macro_config}
            telemetry={telemetry}
            animPreset={store.ui.anim_preset}
            animIntensity={store.ui.anim_intensity}
            animSpeed={store.ui.anim_speed}
            pressedButton={pressedButton}
            pressedVk={pressedVk}
            onChange={(macro_config) =>
              updateActiveProfile((p) => ({ ...p, macro_config }))
            }
            onTogglePlay={() => void bridge.toggleModule("macro").then(setTelemetry)}
            onToggleRecord={() => {
              if (telemetry.macro_recording) {
                void bridge.stopMacroRecording();
              } else {
                void bridge.startMacroRecording();
              }
            }}
            onStartCapturePlayHotkey={() =>
              startCapture({ mode: "hotkey", slot: "macro_play" })
            }
            onStartCaptureRecordHotkey={() =>
              startCapture({ mode: "hotkey", slot: "macro_record" })
            }
            onStartCaptureStepKey={(stepId) =>
              startCapture({ mode: "hotkey", slot: `macro_step:${stepId}` })
            }
            onTestPulse={(kind, code, vk) => {
              triggerVisualPulse(kind, code, vk);
              void bridge.testPulse(kind, code, vk);
            }}
            strings={strings}
          />
        )}

        {activeTab === "settings" && (
          <SettingsTab
            store={store}
            windows={windows}
            version={version}
            onUpdateStore={persistStore}
            onRefreshWindows={refreshWindows}
            onCreateProfile={createProfile}
            onDuplicateProfile={duplicateProfile}
            onDeleteProfile={deleteProfile}
            onExportProfile={(id) => bridge.exportProfile(id)}
            onImportProfile={async (json) => {
              const updated = await bridge.importProfile(json);
              setStore(updated);
              storeRef.current = updated;
              triggerSaveFlash();
            }}
            onStartCaptureSlot={(slot) => startCapture({ mode: "hotkey", slot })}
            onTestPulse={(kind, code, vk) => {
              triggerVisualPulse(kind, code, vk);
              void bridge.testPulse(kind, code, vk);
            }}
            pressedButton={pressedButton}
            pressedVk={pressedVk}
            strings={strings}
          />
        )}
      </main>

      <StatusFooter
        telemetry={telemetry}
        panicHotkey={store.ui.panic_hotkey}
        version={version}
        strings={strings}
      />

      <KeyCaptureModal
        capture={capture}
        conflictLabel={conflictLabel}
        onCancel={cancelCapture}
        onClear={clearCurrentCapture}
        strings={strings}
      />
    </div>
  );
}
