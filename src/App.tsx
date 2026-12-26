import { lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import {
  Keyboard,
  Mouse,
  OctagonX,
  PictureInPicture2,
  Pin,
  Settings2,
} from "lucide-react";

import { AutoClickerTab } from "./components/AutoClickerTab";
import { GuiGuardBanner } from "./components/GuiGuardBanner";
import { KeyCaptureModal } from "./components/KeyCaptureModal";
import { KeyboardTab } from "./components/KeyboardTab";
import { MacroTab } from "./components/MacroTab";
import { SettingsTab } from "./components/SettingsTab";
import { StatusFooter } from "./components/StatusFooter";
import { Titlebar } from "./components/Titlebar";
import { ContextMenu, type ContextMenuItem } from "./components/ui/ContextMenu";
import { t } from "./lib/i18n";
import {
  clearAllHeld,
  clearAllVisuals,
  setKeyHeld as storeSetKeyHeld,
  setMouseHeld as storeSetMouseHeld,
  triggerKeyPulse,
  triggerMousePulse,
} from "./lib/inputVisualStore";
import {
  bridge,
  createDefaultProfile,
  createDefaultStore,
  createDefaultTelemetry,
} from "./lib/tauriBridge";
import { domEventToLayoutVk, domEventToVk, isExtendedVk } from "./lib/vkMap";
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

const HudOverlay = lazy(() =>
  import("./components/HudOverlay").then((m) => ({ default: m.HudOverlay }))
);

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
    return (
      <Suspense fallback={null}>
        <HudOverlay />
      </Suspense>
    );
  }
  return <MainWindow />;
}

function MainWindow() {
  const [activeTab, setActiveTab] = useState<TabId>("mouse");
  const [store, setStore] = useState<AppConfigStore>(createDefaultStore);
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot>(createDefaultTelemetry);
  const [version, setVersion] = useState("0.4.5");
  const [windows, setWindows] = useState<WindowEntry[]>([]);
  const [savedFlash, setSavedFlash] = useState(false);
  const [capture, setCapture] = useState<CaptureRequest>({ mode: "none" });
  const [conflictLabel, setConflictLabel] = useState<string | null>(null);
  const [ctxMenu, setCtxMenu] = useState<{ open: boolean; x: number; y: number }>({
    open: false,
    x: 0,
    y: 0,
  });

  const storeRef = useRef(store);
  const captureRef = useRef(capture);
  const activeTabRef = useRef<TabId>(activeTab);
  const pickTargetRef = useRef<{ kind: "mouse" } | { kind: "macro_step"; stepId: string }>({
    kind: "mouse",
  });
  const flashTimer = useRef<number | null>(null);
  const saveDebounceTimer = useRef<number | null>(null);
  const pendingSaveRef = useRef<AppConfigStore | null>(null);

  storeRef.current = store;
  captureRef.current = capture;
  activeTabRef.current = activeTab;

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
      if (saveDebounceTimer.current !== null) {
        window.clearTimeout(saveDebounceTimer.current);
        saveDebounceTimer.current = null;
      }
      pendingSaveRef.current = null;
      setStore(next);
      storeRef.current = next;
      void bridge.saveStore(next).then((saved) => {
        if (saved) triggerSaveFlash();
      });
    },
    [triggerSaveFlash]
  );

  const persistStoreDebounced = useCallback(
    (next: AppConfigStore) => {
      setStore(next);
      storeRef.current = next;
      pendingSaveRef.current = next;
      if (saveDebounceTimer.current !== null) {
        window.clearTimeout(saveDebounceTimer.current);
      }
      saveDebounceTimer.current = window.setTimeout(() => {
        saveDebounceTimer.current = null;
        const toSave = pendingSaveRef.current;
        pendingSaveRef.current = null;
        if (toSave) {
          void bridge.saveStore(toSave).then((saved) => {
            if (saved) triggerSaveFlash();
          });
        }
      }, 150);
    },
    [triggerSaveFlash]
  );

  const triggerVisualPulse = useCallback((kind: "mouse" | "key", code: string, vk: number | null) => {
    if (storeRef.current.ui.anim_preset === "off") return;
    if (kind === "mouse") {
      const btn: MouseButtonKind =
        code === "right" ? "right" : code === "middle" ? "middle" : "left";
      triggerMousePulse(btn);
    } else if (vk !== null) {
      triggerKeyPulse(vk);
    }
  }, []);

  const setMouseHeld = useCallback((btn: MouseButtonKind, isDown: boolean) => {
    if (isDown && storeRef.current.ui.anim_preset === "off") return;
    storeSetMouseHeld(btn, isDown);
  }, []);

  const setKeyHeld = useCallback((vk: number, isDown: boolean) => {
    if (isDown && storeRef.current.ui.anim_preset === "off") return;
    storeSetKeyHeld(vk, isDown);
  }, []);

  useEffect(() => {
    if (store.ui.anim_preset === "off") {
      clearAllVisuals();
    }
  }, [store.ui.anim_preset]);

  useEffect(() => {
    if (!store.ui.live_gui_preview) {
      clearAllHeld();
    }
  }, [store.ui.live_gui_preview]);

  useEffect(() => {
    const flushPendingSave = () => {
      if (saveDebounceTimer.current !== null) {
        window.clearTimeout(saveDebounceTimer.current);
        saveDebounceTimer.current = null;
      }
      const toSave = pendingSaveRef.current;
      pendingSaveRef.current = null;
      if (toSave) {
        void bridge.saveStore(toSave);
      }
    };
    window.addEventListener("beforeunload", flushPendingSave);
    return () => {
      window.removeEventListener("beforeunload", flushPendingSave);
      flushPendingSave();
    };
  }, []);

  const applyCapturedBinding = useCallback(
    (binding: HotkeyBinding) => {
      const curCap = captureRef.current;
      if (curCap.mode === "none" || curCap.mode === "pick_point") return;

      const curStore = storeRef.current;
      if (curCap.mode === "hotkey") {
        if (curCap.slot.startsWith("macro_step:")) {
          // Always close capture modal even if a mouse button arrived, preventing a stuck scrim.
          if (binding.is_mouse) {
            captureRef.current = { mode: "none" };
            setCapture({ mode: "none" });
            void bridge.cancelCapture();
            return;
          }
          const stepId = curCap.slot.slice("macro_step:".length);
          const bareLabel = binding.label.includes("+")
            ? binding.label.split("+").pop()!.trim()
            : binding.label;
          const ext = isExtendedVk(binding.vk);
          const profiles = curStore.profiles.map((p) => {
            if (p.id !== curStore.active_profile_id) return p;
            const macros = p.macro_config.macros.map((m) => {
              if (m.id !== p.macro_config.active_macro_id) return m;
              const steps = m.steps.map((s) => {
                if (s.id !== stepId) return s;
                if (s.type === "key_tap") {
                  return {
                    ...s,
                    vk: binding.vk,
                    label: bareLabel,
                    ctrl: binding.ctrl,
                    alt: binding.alt,
                    shift: binding.shift,
                    extended: ext,
                  };
                }
                if (s.type === "key_down" || s.type === "key_up") {
                  return { ...s, vk: binding.vk, label: bareLabel, extended: ext };
                }
                return s;
              });
              return { ...m, steps };
            });
            return { ...p, macro_config: { ...p.macro_config, macros } };
          });
          persistStore({ ...curStore, profiles });
        } else {
          const conflict = findConflictSlot(curStore, curCap.slot, binding);
          setConflictLabel(conflict);
          persistStore(applyBindingToSlot(curStore, curCap.slot, binding));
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
      captureRef.current = { mode: "none" };
      setCapture({ mode: "none" });
      void bridge.cancelCapture();
    },
    [persistStore]
  );

  // Block F11 / Alt+Enter fullscreen + optionally animate pressed keys/buttons live while held inside the GUI.
  useEffect(() => {
    function mouseButtonFromDom(button: number): MouseButtonKind | null {
      if (button === 0) return "left";
      if (button === 1) return "middle";
      if (button === 2) return "right";
      return null;
    }

    function onGlobalKeyDown(e: KeyboardEvent) {
      if (e.key === "F11" || (e.altKey && e.key === "Enter")) {
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      if (captureRef.current.mode !== "none") return;
      if (!storeRef.current.ui.live_gui_preview) return;
      if (storeRef.current.ui.anim_preset === "off") return;
      if (activeTabRef.current !== "keyboard" && activeTabRef.current !== "settings") return;
      const mapped = domEventToVk(e);
      if (mapped) {
        setKeyHeld(mapped.vk, true);
      }
    }

    function onGlobalKeyUp(e: KeyboardEvent) {
      const mapped = domEventToVk(e);
      if (mapped) {
        setKeyHeld(mapped.vk, false);
      }
    }

    function onGlobalMouseDown(e: MouseEvent) {
      if (captureRef.current.mode !== "none") return;
      if (!storeRef.current.ui.live_gui_preview) return;
      if (storeRef.current.ui.anim_preset === "off") return;
      if (activeTabRef.current !== "mouse" && activeTabRef.current !== "settings") return;
      if (e.target instanceof Element && e.target.closest(".titlebar")) return;
      const btn = mouseButtonFromDom(e.button);
      if (btn) {
        setMouseHeld(btn, true);
      }
    }

    function onGlobalMouseUp(e: MouseEvent) {
      const btn = mouseButtonFromDom(e.button);
      if (btn) {
        setMouseHeld(btn, false);
      }
    }

    function onVisibilityChange() {
      if (document.hidden) clearAllHeld();
    }

    window.addEventListener("keydown", onGlobalKeyDown, { capture: true });
    window.addEventListener("keyup", onGlobalKeyUp, { capture: true });
    window.addEventListener("mousedown", onGlobalMouseDown, { capture: true });
    window.addEventListener("mouseup", onGlobalMouseUp, { capture: true });
    window.addEventListener("blur", clearAllHeld);
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      window.removeEventListener("keydown", onGlobalKeyDown, { capture: true });
      window.removeEventListener("keyup", onGlobalKeyUp, { capture: true });
      window.removeEventListener("mousedown", onGlobalMouseDown, { capture: true });
      window.removeEventListener("mouseup", onGlobalMouseUp, { capture: true });
      window.removeEventListener("blur", clearAllHeld);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, [setKeyHeld, setMouseHeld]);

  useEffect(() => {
    let cancelled = false;
    let unsubs: Array<() => void> = [];

    void (async () => {
      const state = await bridge.getState();
      if (cancelled) return;
      setStore(state.store);
      storeRef.current = state.store;
      setTelemetry(state.telemetry);
      setVersion(state.version);

      const registered = await Promise.all([
        bridge.onTelemetry((snap) => {
          if (!cancelled) setTelemetry(snap);
        }),
        bridge.onPulse((p) => {
          if (cancelled) return;
          if (p.pressed === true) {
            if (p.kind === "mouse") {
              const btn: MouseButtonKind =
                p.code === "right" ? "right" : p.code === "middle" ? "middle" : "left";
              setMouseHeld(btn, true);
            } else if (p.vk !== null) {
              setKeyHeld(p.vk, true);
            }
          } else if (p.pressed === false) {
            if (p.kind === "mouse") {
              const btn: MouseButtonKind =
                p.code === "right" ? "right" : p.code === "middle" ? "middle" : "left";
              setMouseHeld(btn, false);
            } else if (p.vk !== null) {
              setKeyHeld(p.vk, false);
            }
          } else {
            triggerVisualPulse(p.kind, p.code, p.vk);
          }
        }),
        bridge.onLiveInput((p) => {
          if (cancelled) return;
          // Always process releases even if live_gui_preview was toggled off mid-hold.
          if (p.pressed === false) {
            if (p.kind === "mouse") {
              const btn: MouseButtonKind =
                p.code === "right" ? "right" : p.code === "middle" ? "middle" : "left";
              setMouseHeld(btn, false);
            } else if (p.vk !== null) {
              setKeyHeld(p.vk, false);
            }
            return;
          }
          if (!storeRef.current.ui.live_gui_preview) return;
          if (p.pressed === true) {
            if (p.kind === "mouse") {
              const btn: MouseButtonKind =
                p.code === "right" ? "right" : p.code === "middle" ? "middle" : "left";
              setMouseHeld(btn, true);
            } else if (p.vk !== null) {
              setKeyHeld(p.vk, true);
            }
          } else {
            triggerVisualPulse(p.kind, p.code, p.vk);
          }
        }),
        bridge.onStoreUpdated((next) => {
          if (!cancelled) {
            setStore(next);
            storeRef.current = next;
          }
        }),
        bridge.onCapturedBinding((binding) => {
          if (!cancelled) applyCapturedBinding(binding);
        }),
        bridge.onClearedBinding((slot) => {
          if (!cancelled) {
            persistStore(applyBindingToSlot(storeRef.current, slot, null));
            captureRef.current = { mode: "none" };
            setCapture({ mode: "none" });
            setConflictLabel(null);
          }
        }),
        bridge.onCapturedPoint((pt) => {
          if (!cancelled) {
            const curStore = storeRef.current;
            const target = pickTargetRef.current;
            let profiles;
            if (target.kind === "macro_step") {
              profiles = curStore.profiles.map((p) => {
                if (p.id !== curStore.active_profile_id) return p;
                const macros = p.macro_config.macros.map((m) => {
                  if (m.id !== p.macro_config.active_macro_id) return m;
                  const steps = m.steps.map((s) =>
                    s.id === target.stepId && (s.type === "mouse_click" || s.type === "mouse_move")
                      ? { ...s, x: pt.x, y: pt.y }
                      : s
                  );
                  return { ...m, steps };
                });
                return { ...p, macro_config: { ...p.macro_config, macros } };
              });
            } else {
              profiles = curStore.profiles.map((p) =>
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
            }
            persistStore({ ...curStore, profiles });
            pickTargetRef.current = { kind: "mouse" };
            captureRef.current = { mode: "none" };
            setCapture({ mode: "none" });
          }
        }),
        bridge.onCaptureCancelled(() => {
          if (!cancelled) {
            captureRef.current = { mode: "none" };
            setCapture({ mode: "none" });
            setConflictLabel(null);
          }
        }),
        bridge.onMacroStep((macro_step_index) => {
          if (!cancelled) {
            setTelemetry((prev) => ({ ...prev, macro_step_index }));
          }
        }),
      ]);

      if (cancelled) {
        registered.forEach((fn) => fn());
      } else {
        unsubs = registered;
      }
    })();

    return () => {
      cancelled = true;
      unsubs.forEach((fn) => fn());
      if (flashTimer.current) window.clearTimeout(flashTimer.current);
    };
  }, [applyCapturedBinding, persistStore, setKeyHeld, setMouseHeld, triggerVisualPulse]);

  const startCapture = useCallback((req: CaptureRequest) => {
    setConflictLabel(null);
    captureRef.current = req;
    setCapture(req);
    void bridge.startCapture(req).catch(() => {});
  }, []);

  const cancelCapture = useCallback(() => {
    captureRef.current = { mode: "none" };
    setCapture({ mode: "none" });
    setConflictLabel(null);
    void bridge.cancelCapture().catch(() => {});
  }, []);

  const clearCurrentCapture = useCallback(() => {
    if (captureRef.current.mode === "hotkey" && !captureRef.current.slot.startsWith("macro_step:")) {
      persistStore(applyBindingToSlot(storeRef.current, captureRef.current.slot, null));
    }
    cancelCapture();
  }, [cancelCapture, persistStore]);

  const handleStopMacroRecord = useCallback(() => {
    // Always call stopMacroRecording (it atomically cancels countdown AND stops recording).
    void bridge.stopMacroRecording();
  }, []);

  // DOM keydown fallback so pressing the stop key (or F9) while Cadence is focused ALWAYS stops recording/countdown.
  useEffect(() => {
    const busy =
      telemetry.macro_recording ||
      (telemetry.record_countdown_secs !== null && telemetry.record_countdown_secs > 0);
    if (!busy) return;
    function onKey(e: KeyboardEvent) {
      if (e.repeat) return;
      const mapped = domEventToLayoutVk(e);
      if (!mapped) return;
      const recHk = activeProfile.macro_config.record_hotkey;
      const targetVk = recHk && !recHk.is_mouse ? recHk.vk : 0x78;
      const modsOk =
        !recHk || recHk.is_mouse || (!recHk.ctrl && !recHk.alt && !recHk.shift)
          ? true
          : e.ctrlKey === recHk.ctrl && e.altKey === recHk.alt && e.shiftKey === recHk.shift;
      if (mapped.vk === targetVk && modsOk) {
        e.preventDefault();
        handleStopMacroRecord();
      }
    }
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [
    telemetry.macro_recording,
    telemetry.record_countdown_secs,
    activeProfile.macro_config.record_hotkey,
    handleStopMacroRecord,
  ]);

  const updateActiveProfile = useCallback(
    (updater: (p: typeof activeProfile) => typeof activeProfile) => {
      const cur = storeRef.current;
      const profiles = cur.profiles.map((p) =>
        p.id === cur.active_profile_id ? updater(p) : p
      );
      persistStore({ ...cur, profiles });
    },
    [persistStore]
  );

  const updateActiveProfileDebounced = useCallback(
    (updater: (p: typeof activeProfile) => typeof activeProfile) => {
      const cur = storeRef.current;
      const profiles = cur.profiles.map((p) =>
        p.id === cur.active_profile_id ? updater(p) : p
      );
      persistStoreDebounced({ ...cur, profiles });
    },
    [persistStoreDebounced]
  );

  const createProfile = useCallback(() => {
    const id = `profile-${Date.now()}`;
    const name = `${strings.profilePrefix} ${store.profiles.length + 1}`;
    const next = createDefaultProfile(id, name);
    persistStore({
      ...store,
      active_profile_id: id,
      profiles: [...store.profiles, next],
    });
  }, [persistStore, store, strings.profilePrefix]);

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
        name: `${src.name} (${strings.copySuffix})`,
      };
      persistStore({
        ...store,
        active_profile_id: copyId,
        profiles: [...store.profiles, copy],
      });
    },
    [persistStore, store, strings.copySuffix]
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

  const contextItems: ContextMenuItem[] = [
    {
      id: "ctx-mouse",
      label: telemetry.mouse_running ? strings.stopClicking : strings.startClicking,
      shortcut: activeProfile.mouse.hotkey?.label,
      icon: Mouse,
      onSelect: () => void bridge.toggleModule("mouse").then(setTelemetry),
    },
    {
      id: "ctx-kbd",
      label: telemetry.keyboard_running ? strings.stopKeys : strings.startKeys,
      shortcut: activeProfile.keyboard.hotkey?.label,
      icon: Keyboard,
      onSelect: () => void bridge.toggleModule("keyboard").then(setTelemetry),
    },
    {
      id: "ctx-panic",
      label: strings.panicStop,
      shortcut: store.ui.panic_hotkey?.label,
      icon: OctagonX,
      onSelect: () => void bridge.stopAll().then(setTelemetry),
    },
    { id: "ctx-sep-1", label: "", separator: true, onSelect: () => {} },
    {
      id: "ctx-hud",
      label: strings.toggleHud,
      icon: PictureInPicture2,
      onSelect: () => {
        const hud = { ...store.ui.hud, visible: !store.ui.hud.visible };
        setStore((s) => ({ ...s, ui: { ...s.ui, hud } }));
        void bridge.applyHudSettings(hud);
      },
    },
    {
      id: "ctx-pin",
      label: strings.alwaysOnTop,
      icon: Pin,
      onSelect: () => {
        const next = !store.ui.always_on_top;
        setStore((s) => ({ ...s, ui: { ...s.ui, always_on_top: next } }));
        void bridge.setAlwaysOnTop(next);
      },
    },
    {
      id: "ctx-settings",
      label: strings.tabSettings,
      icon: Settings2,
      onSelect: () => setActiveTab("settings"),
    },
  ];

  return (
    <div
      className="app-shell"
      onContextMenu={(e) => {
        e.preventDefault();
        setCtxMenu({ open: true, x: e.clientX, y: e.clientY });
      }}
    >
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
        onClose={() => {
          if (captureRef.current.mode !== "none") {
            cancelCapture();
          }
          void bridge.closeMain();
        }}
        strings={strings}
      />

      <GuiGuardBanner
        guard={telemetry.guard}
        warning={telemetry.uipi_warning}
        strings={strings}
      />

      <main className="workspace">
        {activeTab === "mouse" && (
          <AutoClickerTab
            config={activeProfile.mouse}
            telemetry={telemetry}
            show3dMouse={store.ui.show_3d_mouse}
            animPreset={store.ui.anim_preset}
            animIntensity={store.ui.anim_intensity}
            animSpeed={store.ui.anim_speed}
            onChange={(mouse) => updateActiveProfile((p) => ({ ...p, mouse }))}
            onChangeDebounced={(mouse) => updateActiveProfileDebounced((p) => ({ ...p, mouse }))}
            onToggle3dMouse={() =>
              persistStore({
                ...store,
                ui: { ...store.ui, show_3d_mouse: !store.ui.show_3d_mouse },
              })
            }
            onChangePreset={changePreset}
            onTestButton={(btn) => {
              triggerVisualPulse("mouse", btn, null);
              void bridge.testPulse("mouse", btn, null);
            }}
            onToggleRun={() => void bridge.toggleModule("mouse").then(setTelemetry)}
            onStartCaptureHotkey={() => startCapture({ mode: "hotkey", slot: "mouse" })}
            onStartPickPoint={() => {
              pickTargetRef.current = { kind: "mouse" };
              startCapture({ mode: "pick_point" });
            }}
            strings={strings}
          />
        )}

        {activeTab === "keyboard" && (
          <KeyboardTab
            config={activeProfile.keyboard}
            telemetry={telemetry}
            show3dKeyboard={store.ui.show_3d_keyboard}
            animPreset={store.ui.anim_preset}
            animIntensity={store.ui.anim_intensity}
            animSpeed={store.ui.anim_speed}
            onChange={(keyboard) => updateActiveProfile((p) => ({ ...p, keyboard }))}
            onChangeDebounced={(keyboard) =>
              updateActiveProfileDebounced((p) => ({ ...p, keyboard }))
            }
            onToggle3dKeyboard={() =>
              persistStore({
                ...store,
                ui: { ...store.ui, show_3d_keyboard: !store.ui.show_3d_keyboard },
              })
            }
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
            windows={windows}
            onRefreshWindows={refreshWindows}
            onChange={(macro_config) =>
              updateActiveProfile((p) => ({ ...p, macro_config }))
            }
            onTogglePlay={() => void bridge.toggleModule("macro").then(setTelemetry)}
            onStartRecordSession={(opts) => void bridge.startMacroRecordingSession(opts)}
            onStopRecord={handleStopMacroRecord}
            onStartCapturePlayHotkey={() =>
              startCapture({ mode: "hotkey", slot: "macro_play" })
            }
            onStartCaptureRecordHotkey={() =>
              startCapture({ mode: "hotkey", slot: "macro_record" })
            }
            onStartCaptureStepKey={(stepId) =>
              startCapture({ mode: "hotkey", slot: `macro_step:${stepId}` })
            }
            onStartPickStepPoint={(stepId) => {
              pickTargetRef.current = { kind: "macro_step", stepId };
              startCapture({ mode: "pick_point" });
            }}
            onExportSequenceFile={(macroId) => bridge.exportSequenceFile(macroId)}
            onImportSequenceFile={async () => {
              const updated = await bridge.importSequenceFile();
              if (!updated) return null;
              setStore(updated);
              storeRef.current = updated;
              triggerSaveFlash();
              const active = updated.profiles.find((p) => p.id === updated.active_profile_id);
              const seq = active?.macro_config.macros.find(
                (m) => m.id === active.macro_config.active_macro_id
              );
              return seq?.name ?? "sequence";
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
            onUpdateStoreDebounced={persistStoreDebounced}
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
            onExportProfileFile={(id) => bridge.exportProfileFile(id)}
            onImportProfileFile={async () => {
              const updated = await bridge.importProfileFile();
              if (!updated) return null;
              setStore(updated);
              storeRef.current = updated;
              triggerSaveFlash();
              const active = updated.profiles.find((p) => p.id === updated.active_profile_id);
              return active?.name ?? "profile";
            }}
            onStartCaptureSlot={(slot) => startCapture({ mode: "hotkey", slot })}
            onTestPulse={(kind, code, vk) => {
              triggerVisualPulse(kind, code, vk);
              void bridge.testPulse(kind, code, vk);
            }}
            strings={strings}
          />
        )}
      </main>

      <StatusFooter
        telemetry={telemetry}
        targetWindow={activeProfile.target_window}
        windows={windows}
        panicHotkey={store.ui.panic_hotkey}
        version={version}
        onRefreshWindows={refreshWindows}
        onSelectTargetWindow={(win) => {
          updateActiveProfile((p) => ({
            ...p,
            target_window: win
              ? {
                  ...p.target_window,
                  enabled: true,
                  hwnd: win.hwnd,
                  process_name: win.process_name,
                  title_contains: win.title,
                }
              : {
                  ...p.target_window,
                  enabled: false,
                  hwnd: null,
                  process_name: null,
                  title_contains: null,
                },
          }));
        }}
        onCapturePanicHotkey={() => startCapture({ mode: "hotkey", slot: "panic" })}
        strings={strings}
      />

      <KeyCaptureModal
        capture={capture}
        conflictLabel={conflictLabel}
        onCancel={cancelCapture}
        onClear={clearCurrentCapture}
        onDomCapture={applyCapturedBinding}
        strings={strings}
      />

      <ContextMenu
        open={ctxMenu.open}
        x={ctxMenu.x}
        y={ctxMenu.y}
        items={contextItems}
        onClose={() => setCtxMenu((m) => ({ ...m, open: false }))}
      />
    </div>
  );
}
