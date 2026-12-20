import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const EMOJI_REGEX = /\p{Extended_Pictographic}/u;

function walk(dir: string, exts: string[]): string[] {
  const out: string[] = [];
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walk(full, exts));
    } else if (exts.some((ext) => entry.name.endsWith(ext))) {
      out.push(full);
    }
  }
  return out;
}

describe("Strict monochrome zero-emoji policy", () => {
  it("contains zero Unicode emojis in src/ and src-tauri/src/", () => {
    const root = process.cwd();
    const files = [
      ...walk(path.join(root, "src"), [".ts", ".tsx", ".css"]),
      ...walk(path.join(root, "src-tauri", "src"), [".rs"]),
    ];
    expect(files.length).toBeGreaterThan(10);

    const offenders: string[] = [];
    for (const file of files) {
      const content = fs.readFileSync(file, "utf8");
      if (EMOJI_REGEX.test(content)) {
        offenders.push(path.relative(root, file));
      }
    }
    expect(offenders).toEqual([]);
  });
});
