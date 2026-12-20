export interface KeycapDef {
  id: string;
  vk: number;
  label: string;
  ariaLabel: string;
  subLabel?: string; // Optional top secondary legend (e.g. "!" above "1")
  units?: number; // Main block quarter-unit span (1U = 4, total 60 per row)
  isFRow?: boolean;
  isMod?: boolean;
  gridCol?: string;
  gridRow?: string;
  icon?: "enter" | "backspace" | "up" | "down" | "left" | "right" | "menu";
}

export interface SpacerDef {
  id: string;
  spacer: true;
  units?: number;
  gridCol?: string;
  gridRow?: string;
}

export type LayoutItem = KeycapDef | SpacerDef;

// Full-size 104-key sleek matte-black low-profile keyboard layout (15U main : 3U nav : 4U numpad)
export const FULL_MAIN_ROWS: LayoutItem[][] = [
  // Row 0: Function row (60 quarter-units)
  [
    { id: "m-esc", vk: 0x1b, label: "ESC", ariaLabel: "ESC", units: 4, isFRow: true, isMod: true },
    { id: "sp-f0", spacer: true, units: 4 },
    { id: "m-f1", vk: 0x70, label: "F1", ariaLabel: "F1", units: 4, isFRow: true, isMod: true },
    { id: "m-f2", vk: 0x71, label: "F2", ariaLabel: "F2", units: 4, isFRow: true, isMod: true },
    { id: "m-f3", vk: 0x72, label: "F3", ariaLabel: "F3", units: 4, isFRow: true, isMod: true },
    { id: "m-f4", vk: 0x73, label: "F4", ariaLabel: "F4", units: 4, isFRow: true, isMod: true },
    { id: "sp-f1", spacer: true, units: 2 },
    { id: "m-f5", vk: 0x74, label: "F5", ariaLabel: "F5", units: 4, isFRow: true, isMod: true },
    { id: "m-f6", vk: 0x75, label: "F6", ariaLabel: "F6", units: 4, isFRow: true, isMod: true },
    { id: "m-f7", vk: 0x76, label: "F7", ariaLabel: "F7", units: 4, isFRow: true, isMod: true },
    { id: "m-f8", vk: 0x77, label: "F8", ariaLabel: "F8", units: 4, isFRow: true, isMod: true },
    { id: "sp-f2", spacer: true, units: 2 },
    { id: "m-f9", vk: 0x78, label: "F9", ariaLabel: "F9", units: 4, isFRow: true, isMod: true },
    { id: "m-f10", vk: 0x79, label: "F10", ariaLabel: "F10", units: 4, isFRow: true, isMod: true },
    { id: "m-f11", vk: 0x7a, label: "F11", ariaLabel: "F11", units: 4, isFRow: true, isMod: true },
    { id: "m-f12", vk: 0x7b, label: "F12", ariaLabel: "F12", units: 4, isFRow: true, isMod: true },
  ],
  // Row 1: Number row (13*4 + 8 = 60)
  [
    { id: "m-grv", vk: 0xc0, label: "`", subLabel: "~", ariaLabel: "`", units: 4 },
    { id: "m-1", vk: 0x31, label: "1", subLabel: "!", ariaLabel: "1", units: 4 },
    { id: "m-2", vk: 0x32, label: "2", subLabel: "@", ariaLabel: "2", units: 4 },
    { id: "m-3", vk: 0x33, label: "3", subLabel: "#", ariaLabel: "3", units: 4 },
    { id: "m-4", vk: 0x34, label: "4", subLabel: "$", ariaLabel: "4", units: 4 },
    { id: "m-5", vk: 0x35, label: "5", subLabel: "%", ariaLabel: "5", units: 4 },
    { id: "m-6", vk: 0x36, label: "6", subLabel: "^", ariaLabel: "6", units: 4 },
    { id: "m-7", vk: 0x37, label: "7", subLabel: "&", ariaLabel: "7", units: 4 },
    { id: "m-8", vk: 0x38, label: "8", subLabel: "*", ariaLabel: "8", units: 4 },
    { id: "m-9", vk: 0x39, label: "9", subLabel: "(", ariaLabel: "9", units: 4 },
    { id: "m-0", vk: 0x30, label: "0", subLabel: ")", ariaLabel: "0", units: 4 },
    { id: "m-min", vk: 0xbd, label: "-", subLabel: "_", ariaLabel: "-", units: 4 },
    { id: "m-eq", vk: 0xbb, label: "=", subLabel: "+", ariaLabel: "=", units: 4 },
    { id: "m-bksp", vk: 0x08, label: "BKSP", ariaLabel: "BKSP", units: 8, isMod: true, icon: "backspace" },
  ],
  // Row 2: QWERTY (6 + 12*4 + 6 = 60)
  [
    { id: "m-tab", vk: 0x09, label: "tab", ariaLabel: "TAB", units: 6, isMod: true },
    { id: "m-q", vk: 0x51, label: "Q", ariaLabel: "Q", units: 4 },
    { id: "m-w", vk: 0x57, label: "W", ariaLabel: "W", units: 4 },
    { id: "m-e", vk: 0x45, label: "E", ariaLabel: "E", units: 4 },
    { id: "m-r", vk: 0x52, label: "R", ariaLabel: "R", units: 4 },
    { id: "m-t", vk: 0x54, label: "T", ariaLabel: "T", units: 4 },
    { id: "m-y", vk: 0x59, label: "Y", ariaLabel: "Y", units: 4 },
    { id: "m-u", vk: 0x55, label: "U", ariaLabel: "U", units: 4 },
    { id: "m-i", vk: 0x49, label: "I", ariaLabel: "I", units: 4 },
    { id: "m-o", vk: 0x4f, label: "O", ariaLabel: "O", units: 4 },
    { id: "m-p", vk: 0x50, label: "P", ariaLabel: "P", units: 4 },
    { id: "m-lb", vk: 0xdb, label: "[", subLabel: "{", ariaLabel: "[", units: 4 },
    { id: "m-rb", vk: 0xdd, label: "]", subLabel: "}", ariaLabel: "]", units: 4 },
    { id: "m-bs", vk: 0xdc, label: "\\", subLabel: "|", ariaLabel: "\\", units: 6 },
  ],
  // Row 3: Home row (7 + 11*4 + 9 = 60)
  [
    { id: "m-caps", vk: 0x14, label: "caps", ariaLabel: "CAPS", units: 7, isMod: true },
    { id: "m-a", vk: 0x41, label: "A", ariaLabel: "A", units: 4 },
    { id: "m-s", vk: 0x53, label: "S", ariaLabel: "S", units: 4 },
    { id: "m-d", vk: 0x44, label: "D", ariaLabel: "D", units: 4 },
    { id: "m-f", vk: 0x46, label: "F", ariaLabel: "F", units: 4 },
    { id: "m-g", vk: 0x47, label: "G", ariaLabel: "G", units: 4 },
    { id: "m-h", vk: 0x48, label: "H", ariaLabel: "H", units: 4 },
    { id: "m-j", vk: 0x4a, label: "J", ariaLabel: "J", units: 4 },
    { id: "m-k", vk: 0x4b, label: "K", ariaLabel: "K", units: 4 },
    { id: "m-l", vk: 0x4c, label: "L", ariaLabel: "L", units: 4 },
    { id: "m-semi", vk: 0xba, label: ";", subLabel: ":", ariaLabel: ";", units: 4 },
    { id: "m-quot", vk: 0xde, label: "'", subLabel: "\"", ariaLabel: "'", units: 4 },
    { id: "m-ent", vk: 0x0d, label: "ENTER", ariaLabel: "ENTER", units: 9, isMod: true, icon: "enter" },
  ],
  // Row 4: Shift row (9 + 10*4 + 11 = 60)
  [
    { id: "m-lsh", vk: 0xa0, label: "shift", ariaLabel: "SHIFT", units: 9, isMod: true },
    { id: "m-z", vk: 0x5a, label: "Z", ariaLabel: "Z", units: 4 },
    { id: "m-x", vk: 0x58, label: "X", ariaLabel: "X", units: 4 },
    { id: "m-c", vk: 0x43, label: "C", ariaLabel: "C", units: 4 },
    { id: "m-v", vk: 0x56, label: "V", ariaLabel: "V", units: 4 },
    { id: "m-b", vk: 0x42, label: "B", ariaLabel: "B", units: 4 },
    { id: "m-n", vk: 0x4e, label: "N", ariaLabel: "N", units: 4 },
    { id: "m-m", vk: 0x4d, label: "M", ariaLabel: "M", units: 4 },
    { id: "m-com", vk: 0xbc, label: ",", subLabel: "<", ariaLabel: ",", units: 4 },
    { id: "m-dot", vk: 0xbe, label: ".", subLabel: ">", ariaLabel: ".", units: 4 },
    { id: "m-sl", vk: 0xbf, label: "/", subLabel: "?", ariaLabel: "/", units: 4 },
    { id: "m-rsh", vk: 0xa1, label: "shift", ariaLabel: "RSHIFT", units: 11, isMod: true },
  ],
  // Row 5: Bottom row (5+5+5+25+5+5+5+5 = 60)
  [
    { id: "m-lctrl", vk: 0xa2, label: "ctrl", ariaLabel: "CTRL", units: 5, isMod: true },
    { id: "m-lwin", vk: 0x5b, label: "win", ariaLabel: "WIN", units: 5, isMod: true },
    { id: "m-lalt", vk: 0xa4, label: "alt", ariaLabel: "ALT", units: 5, isMod: true },
    { id: "m-spc", vk: 0x20, label: "", ariaLabel: "SPACE", units: 25 },
    { id: "m-ralt", vk: 0xa5, label: "alt", ariaLabel: "RALT", units: 5, isMod: true },
    { id: "m-rwin", vk: 0x5c, label: "win", ariaLabel: "RWIN", units: 5, isMod: true },
    { id: "m-menu", vk: 0x5d, label: "menu", ariaLabel: "MENU", units: 5, isMod: true, icon: "menu" },
    { id: "m-rctrl", vk: 0xa3, label: "ctrl", ariaLabel: "RCTRL", units: 5, isMod: true },
  ],
];

// Nav + Inverted-T arrow block (3 columns x 6 rows)
export const FULL_NAV_KEYS: KeycapDef[] = [
  { id: "n-prt", vk: 0x2c, label: "prt", ariaLabel: "PRTSC", isFRow: true, isMod: true, gridCol: "1", gridRow: "1" },
  { id: "n-scr", vk: 0x91, label: "scr", ariaLabel: "SCRLK", isFRow: true, isMod: true, gridCol: "2", gridRow: "1" },
  { id: "n-pau", vk: 0x13, label: "pau", ariaLabel: "PAUSE", isFRow: true, isMod: true, gridCol: "3", gridRow: "1" },

  { id: "n-ins", vk: 0x2d, label: "ins", ariaLabel: "INS", isMod: true, gridCol: "1", gridRow: "2" },
  { id: "n-hom", vk: 0x24, label: "home", ariaLabel: "HOME", isMod: true, gridCol: "2", gridRow: "2" },
  { id: "n-pgu", vk: 0x21, label: "pgup", ariaLabel: "PGUP", isMod: true, gridCol: "3", gridRow: "2" },

  { id: "n-del", vk: 0x2e, label: "del", ariaLabel: "DEL", isMod: true, gridCol: "1", gridRow: "3" },
  { id: "n-end", vk: 0x23, label: "end", ariaLabel: "END", isMod: true, gridCol: "2", gridRow: "3" },
  { id: "n-pgd", vk: 0x22, label: "pgdn", ariaLabel: "PGDN", isMod: true, gridCol: "3", gridRow: "3" },

  { id: "n-up", vk: 0x26, label: "UP", ariaLabel: "UP", isMod: true, gridCol: "2", gridRow: "5", icon: "up" },
  { id: "n-lt", vk: 0x25, label: "LEFT", ariaLabel: "LEFT", isMod: true, gridCol: "1", gridRow: "6", icon: "left" },
  { id: "n-dn", vk: 0x28, label: "DOWN", ariaLabel: "DOWN", isMod: true, gridCol: "2", gridRow: "6", icon: "down" },
  { id: "n-rt", vk: 0x27, label: "RIGHT", ariaLabel: "RIGHT", isMod: true, gridCol: "3", gridRow: "6", icon: "right" },
];

// Full Numpad block (4 columns x 6 rows; Row 1 hosts status LED strip)
export const FULL_NUMPAD_KEYS: KeycapDef[] = [
  { id: "np-nlk", vk: 0x90, label: "num", ariaLabel: "NUMLK", isMod: true, gridCol: "1", gridRow: "2" },
  { id: "np-div", vk: 0x6f, label: "/", ariaLabel: "NUM/", isMod: true, gridCol: "2", gridRow: "2" },
  { id: "np-mul", vk: 0x6a, label: "*", ariaLabel: "NUM*", isMod: true, gridCol: "3", gridRow: "2" },
  { id: "np-sub", vk: 0x6d, label: "-", ariaLabel: "NUM-", isMod: true, gridCol: "4", gridRow: "2" },

  { id: "np-7", vk: 0x67, label: "7", ariaLabel: "NUM7", gridCol: "1", gridRow: "3" },
  { id: "np-8", vk: 0x68, label: "8", ariaLabel: "NUM8", gridCol: "2", gridRow: "3" },
  { id: "np-9", vk: 0x69, label: "9", ariaLabel: "NUM9", gridCol: "3", gridRow: "3" },
  { id: "np-add", vk: 0x6b, label: "+", ariaLabel: "NUM+", isMod: true, gridCol: "4", gridRow: "3 / span 2" },

  { id: "np-4", vk: 0x64, label: "4", ariaLabel: "NUM4", gridCol: "1", gridRow: "4" },
  { id: "np-5", vk: 0x65, label: "5", ariaLabel: "NUM5", gridCol: "2", gridRow: "4" },
  { id: "np-6", vk: 0x66, label: "6", ariaLabel: "NUM6", gridCol: "3", gridRow: "4" },

  { id: "np-1", vk: 0x61, label: "1", ariaLabel: "NUM1", gridCol: "1", gridRow: "5" },
  { id: "np-2", vk: 0x62, label: "2", ariaLabel: "NUM2", gridCol: "2", gridRow: "5" },
  { id: "np-3", vk: 0x63, label: "3", ariaLabel: "NUM3", gridCol: "3", gridRow: "5" },
  { id: "np-ent", vk: 0x0d, label: "ent", ariaLabel: "NUM ENTER", isMod: true, gridCol: "4", gridRow: "5 / span 2" },

  { id: "np-0", vk: 0x60, label: "0", ariaLabel: "NUM0", gridCol: "1 / span 2", gridRow: "6" },
  { id: "np-dot", vk: 0x6e, label: ".", ariaLabel: "NUM.", gridCol: "3", gridRow: "6" },
];
