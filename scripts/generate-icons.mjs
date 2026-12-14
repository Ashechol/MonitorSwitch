import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const ICONS_DIR = path.resolve("src-tauri", "icons");
fs.mkdirSync(ICONS_DIR, { recursive: true });

// 1. Write crisp vector SVG source for documentation / future edits
const appSvg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#0f172a"/>
      <stop offset="55%" stop-color="#172554"/>
      <stop offset="100%" stop-color="#0b132b"/>
    </linearGradient>
    <linearGradient id="screen" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#1e293b"/>
      <stop offset="100%" stop-color="#0f172a"/>
    </linearGradient>
    <linearGradient id="accent1" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="#38bdf8"/>
      <stop offset="100%" stop-color="#60a5fa"/>
    </linearGradient>
    <linearGradient id="accent2" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="#818cf8"/>
      <stop offset="100%" stop-color="#34d399"/>
    </linearGradient>
  </defs>
  <rect x="64" y="64" width="896" height="896" rx="208" fill="url(#bg)"/>
  <rect x="64" y="64" width="896" height="896" rx="208" fill="none" stroke="rgba(255,255,255,0.12)" stroke-width="12"/>
  <rect x="196" y="232" width="632" height="416" rx="52" fill="url(#screen)" stroke="#e2e8f0" stroke-width="34"/>
  <line x1="512" y1="648" x2="512" y2="756" stroke="#e2e8f0" stroke-width="36" stroke-linecap="round"/>
  <line x1="364" y1="764" x2="660" y2="764" stroke="#e2e8f0" stroke-width="38" stroke-linecap="round"/>
  <path d="M336 392 H662 M594 324 L668 392 L594 460" fill="none" stroke="url(#accent1)" stroke-width="38" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M688 504 H362 M430 436 L356 504 L430 572" fill="none" stroke="url(#accent2)" stroke-width="38" stroke-linecap="round" stroke-linejoin="round"/>
</svg>
`;
fs.writeFileSync(path.join(ICONS_DIR, "app-icon.svg"), appSvg, "utf8");

// Pure-Node PNG encoder (RGBA8)
const CRC_TABLE = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  CRC_TABLE[n] = c >>> 0;
}
function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function makeChunk(type, data) {
  const typeBuf = Buffer.from(type, "ascii");
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crcBuf]);
}
function encodePng(width, height, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[y * (stride + 1)] = 0;
    rgba.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  const idat = zlib.deflateSync(raw, { level: 9 });
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    makeChunk("IHDR", ihdr),
    makeChunk("IDAT", idat),
    makeChunk("IEND", Buffer.alloc(0)),
  ]);
}

// Signed distance helpers for ultra-crisp anti-aliased rendering
function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}
function smoothstep(edge0, edge1, x) {
  const t = clamp((x - edge0) / (edge1 - edge0), 0, 1);
  return t * t * (3 - 2 * t);
}
function mix(a, b, t) {
  return a + (b - a) * t;
}
function sdRoundedBox(px, py, cx, cy, hw, hh, r) {
  const qx = Math.abs(px - cx) - hw + r;
  const qy = Math.abs(py - cy) - hh + r;
  return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r;
}
function sdSegment(px, py, ax, ay, bx, by) {
  const pax = px - ax;
  const pay = py - ay;
  const bax = bx - ax;
  const bay = by - ay;
  const h = clamp((pax * bax + pay * bay) / (bax * bax + bay * bay), 0, 1);
  return Math.hypot(pax - bax * h, pay - bay * h);
}
function blendOver(dst, r, g, b, a) {
  if (a <= 0) return dst;
  const outA = a + dst[3] * (1 - a);
  if (outA <= 0) return [0, 0, 0, 0];
  return [
    (r * a + dst[0] * dst[3] * (1 - a)) / outA,
    (g * a + dst[1] * dst[3] * (1 - a)) / outA,
    (b * a + dst[2] * dst[3] * (1 - a)) / outA,
    outA,
  ];
}

function renderAppIcon(size) {
  const buf = Buffer.alloc(size * size * 4);
  const aa = 1.35 / size;
  for (let py = 0; py < size; py++) {
    const y = (py + 0.5) / size;
    for (let px = 0; px < size; px++) {
      const x = (px + 0.5) / size;
      let col = [0, 0, 0, 0];

      // Squircle / rounded square backdrop
      const dBg = sdRoundedBox(x, y, 0.5, 0.5, 0.438, 0.438, 0.205);
      const aBg = 1 - smoothstep(-aa, aa, dBg);
      if (aBg > 0) {
        const g = clamp(x * 0.55 + y * 0.65 - 0.1, 0, 1);
        const r = mix(15, 22, g) + 28 * Math.exp(-((x - 0.28) ** 2 + (y - 0.22) ** 2) * 8);
        const gr = mix(23, 38, g) + 46 * Math.exp(-((x - 0.28) ** 2 + (y - 0.22) ** 2) * 8);
        const bl = mix(46, 94, g) + 74 * Math.exp(-((x - 0.28) ** 2 + (y - 0.22) ** 2) * 8);
        col = blendOver(col, clamp(r, 0, 255), clamp(gr, 0, 255), clamp(bl, 0, 255), aBg);

        // Subtle inner rim highlight
        const dRim = Math.abs(dBg + 0.008) - 0.0055;
        const aRim = (1 - smoothstep(-aa, aa, dRim)) * 0.16 * aBg;
        col = blendOver(col, 255, 255, 255, aRim);
      }

      // Monitor screen fill
      const dScreen = sdRoundedBox(x, y, 0.5, 0.43, 0.308, 0.202, 0.05);
      const aScreenFill = 1 - smoothstep(-aa, aa, dScreen);
      if (aScreenFill > 0) {
        const sg = clamp((x - 0.2) * 1.4, 0, 1);
        col = blendOver(col, mix(24, 15, sg), mix(36, 23, sg), mix(62, 42, sg), aScreenFill * 0.92);
      }

      // Monitor bezel stroke
      const dBezel = Math.abs(dScreen) - 0.0175;
      const aBezel = 1 - smoothstep(-aa, aa, dBezel);
      if (aBezel > 0) {
        col = blendOver(col, 232, 240, 254, aBezel);
      }

      // Monitor stand neck + base
      const dNeck = sdSegment(x, y, 0.5, 0.635, 0.5, 0.745) - 0.0185;
      const dBase = sdSegment(x, y, 0.365, 0.752, 0.635, 0.752) - 0.019;
      const aStand = 1 - smoothstep(-aa, aa, Math.min(dNeck, dBase));
      if (aStand > 0) {
        col = blendOver(col, 226, 236, 250, aStand);
      }

      // Upper arrow (-> right, cyan-blue gradient)
      const dA1 = Math.min(
        sdSegment(x, y, 0.33, 0.382, 0.642, 0.382),
        sdSegment(x, y, 0.585, 0.324, 0.648, 0.382),
        sdSegment(x, y, 0.585, 0.440, 0.648, 0.382)
      ) - 0.019;
      const aA1 = 1 - smoothstep(-aa, aa, dA1);
      if (aA1 > 0) {
        const t = clamp((x - 0.32) / 0.34, 0, 1);
        col = blendOver(col, mix(56, 96, t), mix(189, 165, t), mix(248, 250, t), aA1);
      }

      // Lower arrow (<- left, violet-emerald gradient)
      const dA2 = Math.min(
        sdSegment(x, y, 0.67, 0.494, 0.358, 0.494),
        sdSegment(x, y, 0.415, 0.436, 0.352, 0.494),
        sdSegment(x, y, 0.415, 0.552, 0.352, 0.494)
      ) - 0.019;
      const aA2 = 1 - smoothstep(-aa, aa, dA2);
      if (aA2 > 0) {
        const t = clamp((x - 0.34) / 0.34, 0, 1);
        col = blendOver(col, mix(52, 129, t), mix(211, 140, t), mix(153, 248, t), aA2);
      }

      const idx = (py * size + px) * 4;
      buf[idx] = Math.round(col[0]);
      buf[idx + 1] = Math.round(col[1]);
      buf[idx + 2] = Math.round(col[2]);
      buf[idx + 3] = Math.round(col[3] * 255);
    }
  }
  return encodePng(size, size, buf);
}

function renderTrayIcon(size, monochrome) {
  const buf = Buffer.alloc(size * size * 4);
  const aa = 1.4 / size;
  for (let py = 0; py < size; py++) {
    const y = (py + 0.5) / size;
    for (let px = 0; px < size; px++) {
      const x = (px + 0.5) / size;
      let col = [0, 0, 0, 0];

      // Crisp monitor frame + stand
      const dFrame = Math.abs(sdRoundedBox(x, y, 0.5, 0.41, 0.38, 0.25, 0.07)) - 0.042;
      const dNeck = sdSegment(x, y, 0.5, 0.68, 0.5, 0.82) - 0.042;
      const dBase = sdSegment(x, y, 0.30, 0.84, 0.70, 0.84) - 0.042;
      const dMonitor = Math.min(dFrame, dNeck, dBase);
      const aMonitor = 1 - smoothstep(-aa, aa, dMonitor);

      const dArrow1 = Math.min(
        sdSegment(x, y, 0.28, 0.34, 0.68, 0.34),
        sdSegment(x, y, 0.58, 0.25, 0.69, 0.34),
        sdSegment(x, y, 0.58, 0.43, 0.69, 0.34)
      ) - 0.036;
      const dArrow2 = Math.min(
        sdSegment(x, y, 0.72, 0.49, 0.32, 0.49),
        sdSegment(x, y, 0.42, 0.40, 0.31, 0.49),
        sdSegment(x, y, 0.42, 0.58, 0.31, 0.49)
      ) - 0.036;

      if (monochrome) {
        const dAll = Math.min(dMonitor, dArrow1, dArrow2);
        const aAll = 1 - smoothstep(-aa, aa, dAll);
        col = [0, 0, 0, aAll];
      } else {
        // Dark pill backing for visibility on both light & dark Windows taskbars
        const dFill = sdRoundedBox(x, y, 0.5, 0.41, 0.37, 0.24, 0.06);
        const aFill = 1 - smoothstep(-aa, aa, dFill);
        if (aFill > 0) col = blendOver(col, 15, 23, 42, aFill * 0.92);
        if (aMonitor > 0) col = blendOver(col, 241, 245, 249, aMonitor);
        const aA1 = 1 - smoothstep(-aa, aa, dArrow1);
        if (aA1 > 0) col = blendOver(col, 56, 189, 248, aA1);
        const aA2 = 1 - smoothstep(-aa, aa, dArrow2);
        if (aA2 > 0) col = blendOver(col, 52, 211, 153, aA2);
      }

      const idx = (py * size + px) * 4;
      buf[idx] = Math.round(col[0]);
      buf[idx + 1] = Math.round(col[1]);
      buf[idx + 2] = Math.round(col[2]);
      buf[idx + 3] = Math.round(col[3] * 255);
    }
  }
  return encodePng(size, size, buf);
}

fs.writeFileSync(path.join(ICONS_DIR, "source-1024.png"), renderAppIcon(1024));
fs.writeFileSync(path.join(ICONS_DIR, "tray-icon.png"), renderTrayIcon(32, false));
fs.writeFileSync(path.join(ICONS_DIR, "tray-template.png"), renderTrayIcon(32, true));

console.log("Generated source-1024.png (1024px), tray-icon.png, tray-template.png, app-icon.svg");
