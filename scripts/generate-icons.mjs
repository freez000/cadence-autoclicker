// Pure-Node monochrome icon generator for Cadence (PNG + multi-size ICO).
// Produces crisp B&W geometric switch emblem icons with zero external deps.
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const outDir = path.resolve(process.cwd(), "src-tauri", "icons");
fs.mkdirSync(outDir, { recursive: true });

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, "ascii");
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crcBuf]);
}

function renderIconRgba(size) {
  const buf = Buffer.alloc(size * size * 4);
  const pad = Math.max(2, Math.round(size * 0.1));
  const stroke = Math.max(1, Math.round(size * 0.065));
  const outerMin = pad;
  const outerMax = size - pad - 1;
  const radius = Math.max(2, Math.round(size * 0.16));

  const actSize = Math.max(4, Math.round(size * 0.28));
  const actX0 = Math.round(size * 0.42);
  const actY0 = Math.round(size * 0.42);
  const actX1 = actX0 + actSize - 1;
  const actY1 = actY0 + actSize - 1;

  function insideRoundedRect(x, y, x0, y0, x1, y1, r) {
    if (x < x0 || x > x1 || y < y0 || y > y1) return false;
    const cx = x < x0 + r ? x0 + r : x > x1 - r ? x1 - r : x;
    const cy = y < y0 + r ? y0 + r : y > y1 - r ? y1 - r : y;
    const dx = x - cx;
    const dy = y - cy;
    return dx * dx + dy * dy <= r * r;
  }

  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const idx = (y * size + x) * 4;
      const inBg = insideRoundedRect(x, y, 0, 0, size - 1, size - 1, Math.round(size * 0.2));
      if (!inBg) {
        buf[idx] = 0;
        buf[idx + 1] = 0;
        buf[idx + 2] = 0;
        buf[idx + 3] = 0;
        continue;
      }

      const inOuter = insideRoundedRect(x, y, outerMin, outerMin, outerMax, outerMax, radius);
      const inInner = insideRoundedRect(
        x,
        y,
        outerMin + stroke,
        outerMin + stroke,
        outerMax - stroke,
        outerMax - stroke,
        Math.max(1, radius - stroke)
      );
      const inActuator = x >= actX0 && x <= actX1 && y >= actY0 && y <= actY1;

      if ((inOuter && !inInner) || inActuator) {
        // Pure white (#FFFFFF)
        buf[idx] = 255;
        buf[idx + 1] = 255;
        buf[idx + 2] = 255;
        buf[idx + 3] = 255;
      } else {
        // Matte chassis (#0D0D0D)
        buf[idx] = 13;
        buf[idx + 1] = 13;
        buf[idx + 2] = 13;
        buf[idx + 3] = 255;
      }
    }
  }
  return buf;
}

function encodePng(size, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const stride = size * 4;
  const raw = Buffer.alloc((stride + 1) * size);
  for (let y = 0; y < size; y++) {
    raw[y * (stride + 1)] = 0; // filter: None
    rgba.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  const idat = zlib.deflateSync(raw, { level: 9 });
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([sig, pngChunk("IHDR", ihdr), pngChunk("IDAT", idat), pngChunk("IEND", Buffer.alloc(0))]);
}

function encodeIco(entries) {
  // Modern Windows Vista+ ICO supporting embedded PNG frames
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0); // reserved
  header.writeUInt16LE(1, 2); // type: icon
  header.writeUInt16LE(entries.length, 4);

  const dirEntries = [];
  let offset = 6 + entries.length * 16;
  for (const { size, png } of entries) {
    const dir = Buffer.alloc(16);
    dir[0] = size >= 256 ? 0 : size;
    dir[1] = size >= 256 ? 0 : size;
    dir[2] = 0;
    dir[3] = 0;
    dir.writeUInt16LE(1, 4); // planes
    dir.writeUInt16LE(32, 6); // bpp
    dir.writeUInt32LE(png.length, 8);
    dir.writeUInt32LE(offset, 12);
    dirEntries.push(dir);
    offset += png.length;
  }

  return Buffer.concat([header, ...dirEntries, ...entries.map((e) => e.png)]);
}

const p16 = encodePng(16, renderIconRgba(16));
const p32 = encodePng(32, renderIconRgba(32));
const p48 = encodePng(48, renderIconRgba(48));
const p128 = encodePng(128, renderIconRgba(128));
const p256 = encodePng(256, renderIconRgba(256));

fs.writeFileSync(path.join(outDir, "32x32.png"), p32);
fs.writeFileSync(path.join(outDir, "128x128.png"), p128);
fs.writeFileSync(path.join(outDir, "128x128@2x.png"), p256);
fs.writeFileSync(path.join(outDir, "icon.png"), p256);
fs.writeFileSync(
  path.join(outDir, "icon.ico"),
  encodeIco([
    { size: 16, png: p16 },
    { size: 32, png: p32 },
    { size: 48, png: p48 },
    { size: 256, png: p256 },
  ])
);

console.log("Generated monochrome Cadence icons in", outDir);
