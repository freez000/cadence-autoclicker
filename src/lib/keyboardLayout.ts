export interface KeycapDef {
  vk: number;
  label: string;
  units: number; // Quarter-unit integer spans: 1U = 4, 1.25U = 5, 1.5U = 6, 1.75U = 7, 2U = 8, 2.25U = 9, 6.25U = 25
  isFRow?: boolean;
  icon?: "enter" | "backspace" | "space" | "up" | "down" | "left" | "right";
}

// Exact 75% mechanical keyboard layout: 6 rows x 16U = 64 quarter-unit tracks per row.
export const KEYBOARD_75_ROWS: KeycapDef[][] = [
  // Row 0: Function row (16U = 64)
  [
    { vk: 0x1b, label: "ESC", units: 4, isFRow: true },
    { vk: 0x70, label: "F1", units: 4, isFRow: true },
    { vk: 0x71, label: "F2", units: 4, isFRow: true },
    { vk: 0x72, label: "F3", units: 4, isFRow: true },
    { vk: 0x73, label: "F4", units: 4, isFRow: true },
    { vk: 0x74, label: "F5", units: 4, isFRow: true },
    { vk: 0x75, label: "F6", units: 4, isFRow: true },
    { vk: 0x76, label: "F7", units: 4, isFRow: true },
    { vk: 0x77, label: "F8", units: 4, isFRow: true },
    { vk: 0x78, label: "F9", units: 4, isFRow: true },
    { vk: 0x79, label: "F10", units: 4, isFRow: true },
    { vk: 0x7a, label: "F11", units: 4, isFRow: true },
    { vk: 0x7b, label: "F12", units: 4, isFRow: true },
    { vk: 0x2d, label: "INS", units: 4, isFRow: true },
    { vk: 0x2c, label: "PRT", units: 4, isFRow: true },
    { vk: 0x2e, label: "DEL", units: 4, isFRow: true },
  ],
  // Row 1: Number row (13*4 + 8 + 4 = 64)
  [
    { vk: 0xc0, label: "`", units: 4 },
    { vk: 0x31, label: "1", units: 4 },
    { vk: 0x32, label: "2", units: 4 },
    { vk: 0x33, label: "3", units: 4 },
    { vk: 0x34, label: "4", units: 4 },
    { vk: 0x35, label: "5", units: 4 },
    { vk: 0x36, label: "6", units: 4 },
    { vk: 0x37, label: "7", units: 4 },
    { vk: 0x38, label: "8", units: 4 },
    { vk: 0x39, label: "9", units: 4 },
    { vk: 0x30, label: "0", units: 4 },
    { vk: 0xbd, label: "-", units: 4 },
    { vk: 0xbb, label: "=", units: 4 },
    { vk: 0x08, label: "BKSP", units: 8, icon: "backspace" },
    { vk: 0x24, label: "HOME", units: 4 },
  ],
  // Row 2: QWERTY (6 + 12*4 + 6 + 4 = 64)
  [
    { vk: 0x09, label: "TAB", units: 6 },
    { vk: 0x51, label: "Q", units: 4 },
    { vk: 0x57, label: "W", units: 4 },
    { vk: 0x45, label: "E", units: 4 },
    { vk: 0x52, label: "R", units: 4 },
    { vk: 0x54, label: "T", units: 4 },
    { vk: 0x59, label: "Y", units: 4 },
    { vk: 0x55, label: "U", units: 4 },
    { vk: 0x49, label: "I", units: 4 },
    { vk: 0x4f, label: "O", units: 4 },
    { vk: 0x50, label: "P", units: 4 },
    { vk: 0xdb, label: "[", units: 4 },
    { vk: 0xdd, label: "]", units: 4 },
    { vk: 0xdc, label: "\\", units: 6 },
    { vk: 0x21, label: "PGUP", units: 4 },
  ],
  // Row 3: Home row (7 + 11*4 + 9 + 4 = 64)
  [
    { vk: 0x14, label: "CAPS", units: 7 },
    { vk: 0x41, label: "A", units: 4 },
    { vk: 0x53, label: "S", units: 4 },
    { vk: 0x44, label: "D", units: 4 },
    { vk: 0x46, label: "F", units: 4 },
    { vk: 0x47, label: "G", units: 4 },
    { vk: 0x48, label: "H", units: 4 },
    { vk: 0x4a, label: "J", units: 4 },
    { vk: 0x4b, label: "K", units: 4 },
    { vk: 0x4c, label: "L", units: 4 },
    { vk: 0xba, label: ";", units: 4 },
    { vk: 0xde, label: "'", units: 4 },
    { vk: 0x0d, label: "ENTER", units: 9, icon: "enter" },
    { vk: 0x22, label: "PGDN", units: 4 },
  ],
  // Row 4: Shift row (9 + 10*4 + 7 + 4 + 4 = 64)
  [
    { vk: 0xa0, label: "SHIFT", units: 9 },
    { vk: 0x5a, label: "Z", units: 4 },
    { vk: 0x58, label: "X", units: 4 },
    { vk: 0x43, label: "C", units: 4 },
    { vk: 0x56, label: "V", units: 4 },
    { vk: 0x42, label: "B", units: 4 },
    { vk: 0x4e, label: "N", units: 4 },
    { vk: 0x4d, label: "M", units: 4 },
    { vk: 0xbc, label: ",", units: 4 },
    { vk: 0xbe, label: ".", units: 4 },
    { vk: 0xbf, label: "/", units: 4 },
    { vk: 0xa1, label: "RSHIFT", units: 7 },
    { vk: 0x26, label: "UP", units: 4, icon: "up" },
    { vk: 0x23, label: "END", units: 4 },
  ],
  // Row 5: Bottom row (5+5+5+25+4+4+4+4+4+4 = 64)
  [
    { vk: 0xa2, label: "CTRL", units: 5 },
    { vk: 0x5b, label: "WIN", units: 5 },
    { vk: 0xa4, label: "ALT", units: 5 },
    { vk: 0x20, label: "SPACE", units: 25, icon: "space" },
    { vk: 0xa5, label: "RALT", units: 4 },
    { vk: 0xa3, label: "RCTRL", units: 4 },
    { vk: 0x25, label: "LEFT", units: 4, icon: "left" },
    { vk: 0x28, label: "DOWN", units: 4, icon: "down" },
    { vk: 0x27, label: "RIGHT", units: 4, icon: "right" },
    { vk: 0x90, label: "NUM", units: 4 },
  ],
];

export const MINI_KEYCAPS: KeycapDef[] = [
  { vk: 0x57, label: "W", units: 4 },
  { vk: 0x45, label: "E", units: 4 },
  { vk: 0x41, label: "A", units: 4 },
  { vk: 0x53, label: "S", units: 4 },
  { vk: 0x44, label: "D", units: 4 },
  { vk: 0x20, label: "SPACE", units: 8, icon: "space" },
];
