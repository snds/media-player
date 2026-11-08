// Draws the raw input for make-clip.sh: 8 s of 192x108 yuv420p frames at 24 fps, with a bar that moves
// and a frame counter in brightness, and a 1 kHz stereo tone as s16le at 48 kHz.
/* global process, Buffer */
import { writeFileSync } from 'node:fs';

const [dir] = process.argv.slice(2);
const W = 192, H = 108, FPS = 24, SECONDS = 8, RATE = 48_000;

const frames = [];
for (let n = 0; n < FPS * SECONDS; n++) {
  const y = Buffer.alloc(W * H);
  const bar = Math.floor((n / (FPS * SECONDS)) * W);
  for (let row = 0; row < H; row++) {
    for (let col = 0; col < W; col++) {
      const base = 40 + ((col * 4 + n * 2) % 160);
      y[row * W + col] = Math.abs(col - bar) < 6 ? 235 : base;
    }
  }
  const u = Buffer.alloc((W / 2) * (H / 2), 128 + ((n * 3) % 64));
  const v = Buffer.alloc((W / 2) * (H / 2), 160 - ((n * 2) % 64));
  frames.push(y, u, v);
}
writeFileSync(`${dir}/frames.yuv`, Buffer.concat(frames));

const pcm = Buffer.alloc(RATE * SECONDS * 4);
for (let i = 0; i < RATE * SECONDS; i++) {
  const s = Math.round(Math.sin((2 * Math.PI * 1000 * i) / RATE) * 8000);
  pcm.writeInt16LE(s, i * 4);
  pcm.writeInt16LE(s, i * 4 + 2);
}
writeFileSync(`${dir}/tone.pcm`, pcm);
