import { useSyncExternalStore } from "react";

import type { MouseButtonKind } from "../types/cadence";

export interface MouseVisualState {
  heldButtons: readonly MouseButtonKind[];
  pulsedButton: MouseButtonKind | null;
}

export interface KeyboardVisualState {
  heldVks: readonly number[];
  pulsedVk: number | null;
}

const mouseListeners = new Set<() => void>();
const keyListeners = new Set<() => void>();

let mouseState: MouseVisualState = {
  heldButtons: [],
  pulsedButton: null,
};

let keyState: KeyboardVisualState = {
  heldVks: [],
  pulsedVk: null,
};

let mousePulseTimer: number | null = null;
let keyPulseTimer: number | null = null;

function notifyMouse() {
  mouseListeners.forEach((fn) => fn());
}

function notifyKeys() {
  keyListeners.forEach((fn) => fn());
}

function subscribeMouse(cb: () => void): () => void {
  mouseListeners.add(cb);
  return () => {
    mouseListeners.delete(cb);
  };
}

function subscribeKeys(cb: () => void): () => void {
  keyListeners.add(cb);
  return () => {
    keyListeners.delete(cb);
  };
}

function getMouseSnapshot(): MouseVisualState {
  return mouseState;
}

function getKeySnapshot(): KeyboardVisualState {
  return keyState;
}

export function setMouseHeld(btn: MouseButtonKind, isDown: boolean): void {
  const prev = mouseState.heldButtons;
  const has = prev.includes(btn);
  if (isDown === has) return;
  mouseState = {
    ...mouseState,
    heldButtons: isDown ? [...prev, btn] : prev.filter((x) => x !== btn),
  };
  notifyMouse();
}

export function setKeyHeld(vk: number, isDown: boolean): void {
  const prev = keyState.heldVks;
  const has = prev.includes(vk);
  if (isDown === has) return;
  keyState = {
    ...keyState,
    heldVks: isDown ? [...prev, vk] : prev.filter((x) => x !== vk),
  };
  notifyKeys();
}

export function triggerMousePulse(btn: MouseButtonKind, durationMs = 115): void {
  if (mousePulseTimer !== null) {
    window.clearTimeout(mousePulseTimer);
    mousePulseTimer = null;
  }
  if (mouseState.pulsedButton !== btn) {
    mouseState = { ...mouseState, pulsedButton: btn };
    notifyMouse();
  }
  mousePulseTimer = window.setTimeout(() => {
    mousePulseTimer = null;
    if (mouseState.pulsedButton !== null) {
      mouseState = { ...mouseState, pulsedButton: null };
      notifyMouse();
    }
  }, durationMs);
}

export function triggerKeyPulse(vk: number, durationMs = 115): void {
  if (keyPulseTimer !== null) {
    window.clearTimeout(keyPulseTimer);
    keyPulseTimer = null;
  }
  if (keyState.pulsedVk !== vk) {
    keyState = { ...keyState, pulsedVk: vk };
    notifyKeys();
  }
  keyPulseTimer = window.setTimeout(() => {
    keyPulseTimer = null;
    if (keyState.pulsedVk !== null) {
      keyState = { ...keyState, pulsedVk: null };
      notifyKeys();
    }
  }, durationMs);
}

export function clearAllHeld(): void {
  if (mouseState.heldButtons.length > 0) {
    mouseState = { ...mouseState, heldButtons: [] };
    notifyMouse();
  }
  if (keyState.heldVks.length > 0) {
    keyState = { ...keyState, heldVks: [] };
    notifyKeys();
  }
}

export function clearAllVisuals(): void {
  if (mousePulseTimer !== null) {
    window.clearTimeout(mousePulseTimer);
    mousePulseTimer = null;
  }
  if (keyPulseTimer !== null) {
    window.clearTimeout(keyPulseTimer);
    keyPulseTimer = null;
  }
  if (mouseState.heldButtons.length > 0 || mouseState.pulsedButton !== null) {
    mouseState = { heldButtons: [], pulsedButton: null };
    notifyMouse();
  }
  if (keyState.heldVks.length > 0 || keyState.pulsedVk !== null) {
    keyState = { heldVks: [], pulsedVk: null };
    notifyKeys();
  }
}

export function resetInputVisualStore(): void {
  clearAllVisuals();
}

export function useMouseVisualState(): MouseVisualState {
  return useSyncExternalStore(subscribeMouse, getMouseSnapshot, getMouseSnapshot);
}

export function useKeyboardVisualState(): KeyboardVisualState {
  return useSyncExternalStore(subscribeKeys, getKeySnapshot, getKeySnapshot);
}

/** Narrow boolean selector so pressing/releasing a key re-renders only that keycap. */
export function useKeyIsPressed(vk: number): boolean {
  return useSyncExternalStore(
    subscribeKeys,
    () => keyState.pulsedVk === vk || keyState.heldVks.includes(vk),
    () => false
  );
}

/** Narrow boolean selector so pressing/releasing a mouse button re-renders only that button. */
export function useMouseButtonIsPressed(btn: MouseButtonKind): boolean {
  return useSyncExternalStore(
    subscribeMouse,
    () => mouseState.pulsedButton === btn || mouseState.heldButtons.includes(btn),
    () => false
  );
}

// Isolated save-flash signal so Titlebar's Check icon flashes without re-rendering MainWindow.
const saveFlashListeners = new Set<() => void>();
let saveFlashActive = false;
let saveFlashTimer: number | null = null;

function notifySaveFlash() {
  saveFlashListeners.forEach((fn) => fn());
}

function subscribeSaveFlash(cb: () => void): () => void {
  saveFlashListeners.add(cb);
  return () => {
    saveFlashListeners.delete(cb);
  };
}

export function triggerSaveFlash(durationMs = 1200): void {
  if (!saveFlashActive) {
    saveFlashActive = true;
    notifySaveFlash();
  }
  if (saveFlashTimer !== null) {
    window.clearTimeout(saveFlashTimer);
  }
  saveFlashTimer = window.setTimeout(() => {
    saveFlashTimer = null;
    if (saveFlashActive) {
      saveFlashActive = false;
      notifySaveFlash();
    }
  }, durationMs);
}

export function resetSaveFlash(): void {
  if (saveFlashTimer !== null) {
    window.clearTimeout(saveFlashTimer);
    saveFlashTimer = null;
  }
  if (saveFlashActive) {
    saveFlashActive = false;
    notifySaveFlash();
  }
}

export function useSaveFlash(): boolean {
  return useSyncExternalStore(
    subscribeSaveFlash,
    () => saveFlashActive,
    () => false
  );
}
