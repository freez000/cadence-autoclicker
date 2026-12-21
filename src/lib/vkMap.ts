// Maps DOM KeyboardEvent.code / key to Windows Virtual-Key (VK) codes + display legends.

const CODE_TO_VK: Record<string, { vk: number; label: string }> = {
  Escape: { vk: 0x1b, label: "ESC" },
  F1: { vk: 0x70, label: "F1" },
  F2: { vk: 0x71, label: "F2" },
  F3: { vk: 0x72, label: "F3" },
  F4: { vk: 0x73, label: "F4" },
  F5: { vk: 0x74, label: "F5" },
  F6: { vk: 0x75, label: "F6" },
  F7: { vk: 0x76, label: "F7" },
  F8: { vk: 0x77, label: "F8" },
  F9: { vk: 0x78, label: "F9" },
  F10: { vk: 0x79, label: "F10" },
  F11: { vk: 0x7a, label: "F11" },
  F12: { vk: 0x7b, label: "F12" },
  Backquote: { vk: 0xc0, label: "`" },
  Minus: { vk: 0xbd, label: "-" },
  Equal: { vk: 0xbb, label: "=" },
  Backspace: { vk: 0x08, label: "BKSP" },
  Tab: { vk: 0x09, label: "TAB" },
  BracketLeft: { vk: 0xdb, label: "[" },
  BracketRight: { vk: 0xdd, label: "]" },
  Backslash: { vk: 0xdc, label: "\\" },
  CapsLock: { vk: 0x14, label: "CAPS" },
  Semicolon: { vk: 0xba, label: ";" },
  Quote: { vk: 0xde, label: "'" },
  Enter: { vk: 0x0d, label: "ENTER" },
  ShiftLeft: { vk: 0xa0, label: "SHIFT" },
  ShiftRight: { vk: 0xa1, label: "RSHIFT" },
  Comma: { vk: 0xbc, label: "," },
  Period: { vk: 0xbe, label: "." },
  Slash: { vk: 0xbf, label: "/" },
  ControlLeft: { vk: 0xa2, label: "CTRL" },
  ControlRight: { vk: 0xa3, label: "RCTRL" },
  MetaLeft: { vk: 0x5b, label: "WIN" },
  MetaRight: { vk: 0x5c, label: "RWIN" },
  AltLeft: { vk: 0xa4, label: "ALT" },
  AltRight: { vk: 0xa5, label: "RALT" },
  ContextMenu: { vk: 0x5d, label: "MENU" },
  Space: { vk: 0x20, label: "SPACE" },
  PrintScreen: { vk: 0x2c, label: "PRTSC" },
  ScrollLock: { vk: 0x91, label: "SCRLK" },
  Pause: { vk: 0x13, label: "PAUSE" },
  Insert: { vk: 0x2d, label: "INS" },
  Home: { vk: 0x24, label: "HOME" },
  PageUp: { vk: 0x21, label: "PGUP" },
  Delete: { vk: 0x2e, label: "DEL" },
  End: { vk: 0x23, label: "END" },
  PageDown: { vk: 0x22, label: "PGDN" },
  ArrowUp: { vk: 0x26, label: "UP" },
  ArrowDown: { vk: 0x28, label: "DOWN" },
  ArrowLeft: { vk: 0x25, label: "LEFT" },
  ArrowRight: { vk: 0x27, label: "RIGHT" },
  NumLock: { vk: 0x90, label: "NUMLK" },
  NumpadDivide: { vk: 0x6f, label: "NUM/" },
  NumpadMultiply: { vk: 0x6a, label: "NUM*" },
  NumpadSubtract: { vk: 0x6d, label: "NUM-" },
  NumpadAdd: { vk: 0x6b, label: "NUM+" },
  NumpadDecimal: { vk: 0x6e, label: "NUM." },
  NumpadEnter: { vk: 0x0d, label: "ENTER" },
};

export function domEventToVk(e: KeyboardEvent): { vk: number; label: string } | null {
  if (CODE_TO_VK[e.code]) return CODE_TO_VK[e.code];
  if (/^Key([A-Z])$/.test(e.code)) {
    const ch = e.code.slice(3);
    return { vk: ch.charCodeAt(0), label: ch };
  }
  if (/^Digit([0-9])$/.test(e.code)) {
    const d = e.code.slice(5);
    return { vk: d.charCodeAt(0), label: d };
  }
  if (/^Numpad([0-9])$/.test(e.code)) {
    const d = Number(e.code.slice(6));
    return { vk: 0x60 + d, label: `NUM${d}` };
  }
  if (e.key && e.key.length === 1) {
    const up = e.key.toUpperCase();
    const code = up.charCodeAt(0);
    if ((code >= 0x41 && code <= 0x5a) || (code >= 0x30 && code <= 0x39)) {
      return { vk: code, label: up };
    }
  }
  return null;
}

export function isExtendedVk(vk: number): boolean {
  return (
    (vk >= 0x21 && vk <= 0x28) ||
    vk === 0x2d ||
    vk === 0x2e ||
    (vk >= 0x5b && vk <= 0x5d) ||
    vk === 0x6f ||
    vk === 0x90 ||
    vk === 0xa3 ||
    vk === 0xa5
  );
}

/**
 * Layout-aware VK resolver for printable A-Z / 0-9 keys (supports AZERTY/QWERTZ/etc.),
 * falling back to physical `e.code` for function, navigation, and modifier keys.
 */
export function domEventToLayoutVk(e: KeyboardEvent): { vk: number; label: string } | null {
  if (e.key && e.key.length === 1) {
    const up = e.key.toUpperCase();
    const code = up.charCodeAt(0);
    if ((code >= 0x41 && code <= 0x5a) || (code >= 0x30 && code <= 0x39)) {
      return { vk: code, label: up };
    }
  }
  return domEventToVk(e);
}

export function isModifierCode(code: string): boolean {
  return (
    code === "ShiftLeft" ||
    code === "ShiftRight" ||
    code === "ControlLeft" ||
    code === "ControlRight" ||
    code === "AltLeft" ||
    code === "AltRight" ||
    code === "MetaLeft" ||
    code === "MetaRight"
  );
}

export function formatDomBindingLabel(
  label: string,
  ctrl: boolean,
  alt: boolean,
  shift: boolean
): string {
  const parts: string[] = [];
  if (ctrl) parts.push("CTRL");
  if (alt) parts.push("ALT");
  if (shift) parts.push("SHIFT");
  parts.push(label);
  return parts.join(" + ");
}
