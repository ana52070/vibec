// 生成 1024x1024 源图标：白底、黑色粗框、左上红块（vibec 的“画布 ⇄ 代码”）
import zlib from "node:zlib";
import fs from "node:fs";
const N = 1024, px = Buffer.alloc(N * N * 4);
const set = (x, y, [r, g, b]) => { const i = (y * N + x) * 4; px[i] = r; px[i + 1] = g; px[i + 2] = b; px[i + 3] = 255; };
for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
  let c = [255, 255, 255];
  const frame = x < 96 || y < 96 || x >= N - 96 || y >= N - 96;
  if (frame) c = [17, 17, 17];
  if (x >= 180 && x < 520 && y >= 180 && y < 520) c = [214, 40, 40];
  if (x >= 600 && x < 844 && y >= 600 && y < 844) c = [17, 17, 17];
  if (y >= 340 && y < 372 && x >= 520 && x < 722) c = [17, 17, 17];
  if (x >= 690 && x < 722 && y >= 340 && y < 600) c = [17, 17, 17];
  set(x, y, c);
}
const raw = Buffer.alloc((N * 4 + 1) * N);
for (let y = 0; y < N; y++) { raw[y * (N * 4 + 1)] = 0; px.copy(raw, y * (N * 4 + 1) + 1, y * N * 4, (y + 1) * N * 4); }
const crc = (b) => { let c, t = []; for (let n = 0; n < 256; n++) { c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } let r = 0xffffffff; for (const x of b) r = t[(r ^ x) & 255] ^ (r >>> 8); return (r ^ 0xffffffff) >>> 0; };
const chunk = (type, data) => { const l = Buffer.alloc(4); l.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([l, td, c]); };
const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(N, 0); ihdr.writeUInt32BE(N, 4); ihdr[8] = 8; ihdr[9] = 6;
fs.writeFileSync(process.argv[2], Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", zlib.deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]));
