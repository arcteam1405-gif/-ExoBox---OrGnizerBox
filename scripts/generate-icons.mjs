// تولید آیکون‌های برنامه بدون وابستگی خارجی (PNG + ICO چندسایز برای ویندوز).
// اجرا: npm run desktop:icons
import {deflateSync} from 'node:zlib';
import {mkdirSync, writeFileSync, statSync} from 'node:fs';
import {dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';

const projectRoot = dirname(dirname(fileURLToPath(import.meta.url)));
const iconsDir = join(projectRoot, 'src-tauri', 'icons');
mkdirSync(iconsDir, {recursive: true});

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(buffer) {
  let c = 0xffffffff;
  for (const byte of buffer) {
    c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length, 0);
  const typeBuffer = Buffer.from(type, 'ascii');
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuffer, data])), 0);
  return Buffer.concat([length, typeBuffer, data, crc]);
}

function insideRounded(x, y, x0, y0, x1, y1, radius) {
  const cx = (x0 + x1) / 2;
  const cy = (y0 + y1) / 2;
  const hw = (x1 - x0) / 2;
  const hh = (y1 - y0) / 2;
  const dx = Math.max(Math.abs(x - cx) - hw + radius, 0);
  const dy = Math.max(Math.abs(y - cy) - hh + radius, 0);
  return dx * dx + dy * dy <= radius * radius;
}

function insideTriangle(x, y, [ax, ay], [bx, by], [cx, cy]) {
  const d1 = (x - bx) * (ay - by) - (ax - bx) * (y - by);
  const d2 = (x - cx) * (by - cy) - (bx - cx) * (y - cy);
  const d3 = (x - ax) * (cy - ay) - (cx - ax) * (y - ay);
  const hasNeg = d1 < 0 || d2 < 0 || d3 < 0;
  const hasPos = d1 > 0 || d2 > 0 || d3 > 0;
  return !(hasNeg && hasPos);
}

const lerp = (a, b, t) => a + (b - a) * t;
const clamp01 = (value) => Math.min(1, Math.max(0, value));

// طرح آیکون: کاشی تیره، صفحه آبی، نوار فیلم و مثلث پخش
function sampleIcon(x, y) {
  let r = 0;
  let g = 0;
  let b = 0;
  let a = 0;

  const paint = (cr, cg, cb, ca) => {
    const alpha = clamp01(ca);
    if (alpha <= 0) return;
    const nextAlpha = alpha + a * (1 - alpha);
    if (nextAlpha <= 0) return;
    r = (cr * alpha + r * a * (1 - alpha)) / nextAlpha;
    g = (cg * alpha + g * a * (1 - alpha)) / nextAlpha;
    b = (cb * alpha + b * a * (1 - alpha)) / nextAlpha;
    a = nextAlpha;
  };

  if (!insideRounded(x, y, 0.015, 0.015, 0.985, 0.985, 0.225)) {
    return [0, 0, 0, 0];
  }

  const tone = (x + y) / 2;
  paint(lerp(20, 6, tone), lerp(30, 11, tone), lerp(54, 20, tone), 1);

  const glow = Math.pow(Math.max(0, 1 - Math.hypot(x - 0.5, y - 0.44) / 0.62), 2);
  paint(10, 132, 255, glow * 0.34);

  // قاب آبی صفحه
  if (insideRounded(x, y, 0.135, 0.225, 0.865, 0.775, 0.075)) {
    if (insideRounded(x, y, 0.163, 0.253, 0.837, 0.747, 0.055)) {
      paint(8, 15, 28, 1);
    } else {
      paint(lerp(10, 70, y), lerp(132, 170, x), 255, 0.92);
    }
  }

  // سوراخ‌های نوار فیلم در دو طرف
  const holes = [0.325, 0.435, 0.555, 0.665];
  for (const holeY of holes) {
    if (insideRounded(x, y, 0.205, holeY - 0.028, 0.255, holeY + 0.028, 0.012)) {
      paint(226, 236, 250, 0.85);
    }
    if (insideRounded(x, y, 0.745, holeY - 0.028, 0.795, holeY + 0.028, 0.012)) {
      paint(226, 236, 250, 0.85);
    }
  }

  // مثلث پخش
  if (insideTriangle(x, y, [0.415, 0.345], [0.415, 0.655], [0.655, 0.5])) {
    paint(255, 255, 255, 0.97);
  }

  return [r, g, b, a];
}

function encodePng(size) {
  const bytesPerRow = size * 4;
  const raw = Buffer.alloc(size * (bytesPerRow + 1));
  const samples = size <= 64 ? 4 : 3;

  for (let y = 0; y < size; y++) {
    const rowOffset = y * (bytesPerRow + 1);
    raw[rowOffset] = 0;
    for (let x = 0; x < size; x++) {
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (let sy = 0; sy < samples; sy++) {
        for (let sx = 0; sx < samples; sx++) {
          const px = (x + (sx + 0.5) / samples) / size;
          const py = (y + (sy + 0.5) / samples) / size;
          const [cr, cg, cb, ca] = sampleIcon(px, py);
          r += cr * ca;
          g += cg * ca;
          b += cb * ca;
          a += ca;
        }
      }
      const count = samples * samples;
      const alpha = a / count;
      const offset = rowOffset + 1 + x * 4;
      if (alpha > 0) {
        raw[offset] = Math.round(r / count / alpha);
        raw[offset + 1] = Math.round(g / count / alpha);
        raw[offset + 2] = Math.round(b / count / alpha);
        raw[offset + 3] = Math.round(clamp01(alpha) * 255);
      }
    }
  }

  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', deflateSync(raw, {level: 9})),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

function buildIco(entries) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(entries.length, 4);

  const directory = Buffer.alloc(16 * entries.length);
  let offset = 6 + 16 * entries.length;

  entries.forEach((entry, index) => {
    const position = index * 16;
    directory[position] = entry.size >= 256 ? 0 : entry.size;
    directory[position + 1] = entry.size >= 256 ? 0 : entry.size;
    directory[position + 2] = 0;
    directory[position + 3] = 0;
    directory.writeUInt16LE(1, position + 4);
    directory.writeUInt16LE(32, position + 6);
    directory.writeUInt32LE(entry.buffer.length, position + 8);
    directory.writeUInt32LE(offset, position + 12);
    offset += entry.buffer.length;
  });

  return Buffer.concat([header, directory, ...entries.map((entry) => entry.buffer)]);
}

const sizes = [
  {name: '32x32.png', size: 32},
  {name: '128x128.png', size: 128},
  {name: '128x128@2x.png', size: 256},
  {name: 'icon.png', size: 512},
];

const pngBySize = new Map();
for (const {name, size} of sizes) {
  const buffer = encodePng(size);
  pngBySize.set(size, buffer);
  writeFileSync(join(iconsDir, name), buffer);
}

const icoEntries = [16, 32, 48, 64, 128, 256].map((size) => ({
  size,
  buffer: pngBySize.get(size) || encodePng(size),
}));
writeFileSync(join(iconsDir, 'icon.ico'), buildIco(icoEntries));

for (const {name} of [...sizes, {name: 'icon.ico'}]) {
  const stats = statSync(join(iconsDir, name));
  console.log(`✓ ${name} (${(stats.size / 1024).toFixed(1)} KB)`);
}
