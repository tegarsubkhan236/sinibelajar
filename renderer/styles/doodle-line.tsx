import React from "react";
import { AbsoluteFill, interpolate, random, useCurrentFrame, useVideoConfig } from "remotion";

// Doodle: wobbly pen outlines that "boil" (re-jitter every few frames), colour blobs slightly off the lines.
export default function Scene() {
  const frame = useCurrentFrame();
  const { durationInFrames } = useVideoConfig();
  const last = Math.max(durationInFrames - 1, 2);
  const step = Math.floor(frame / 5);
  const j = (key: string, amp: number) => (random(key + step) - 0.5) * amp;
  const tau = interpolate(frame, [14, last - 8], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const t = 0.86 * tau * tau;
  const r = 22;
  const cx = 60 + 520 * t + 0.327 * r;
  const cy = 120 + 180 * t - 0.945 * r;
  const spin = (t * 550) / r;
  const pen = { fill: "none", stroke: "#222", strokeWidth: 3, strokeLinecap: "round", strokeLinejoin: "round" } as const;
  const wobbly = (k: string, x1: number, y1: number, x2: number, y2: number) => {
    const n = 8;
    const pts = Array.from({ length: n + 1 }, (_, i) => `${x1 + ((x2 - x1) * i) / n + j(k + "x" + i, 3)},${y1 + ((y2 - y1) * i) / n + j(k + "y" + i, 3)}`);
    return "M" + pts.join(" L");
  };
  const ring = (rad: number, k: string) =>
    "M" + Array.from({ length: 19 }, (_, i) => `${cx + (rad + j(k + (i % 18), 3)) * Math.cos((i * Math.PI) / 9)},${cy + (rad + j(k + (i % 18), 3)) * Math.sin((i * Math.PI) / 9)}`).join(" L");
  const swirl = "M" + Array.from({ length: 24 }, (_, i) => {
    const a = i * 0.6 + spin;
    return `${cx + (i * 0.7 + 1) * Math.cos(a) + j("w" + i, 1.5)},${cy + (i * 0.7 + 1) * Math.sin(a) + j("v" + i, 1.5)}`;
  }).join(" L");

  return (
    <AbsoluteFill style={{ background: "#fffdf7" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        <polygon points="68,126 590,306 590,330 68,330" fill="#bfe3d0" />
        <path d={wobbly("s", 60, 120, 580, 300)} {...pen} />
        <path d={`${wobbly("l", 60, 120, 60, 300)} ${wobbly("b", 60, 300, 580, 300)}`} {...pen} />
        {[0, 1, 2, 3, 4, 5, 6, 7].map((i) => {
          const x = 130 + i * 55;
          const y = 120 + (x - 60) * 0.346 + 12;
          return <path key={i} d={wobbly("h" + i, x, y, x - 14, y + 18)} {...pen} strokeWidth={2} />;
        })}
        <circle cx={cx + 4} cy={cy + 3} r={r - 1} fill="#ffb703" />
        <path d={ring(r, "r")} {...pen} />
        <path d={swirl} {...pen} strokeWidth={2} />
        <g opacity={interpolate(tau, [0.1, 0.3], [0, 1], { extrapolateRight: "clamp" })}>
          {[0, 1, 2].map((i) => (
            <path key={i} d={wobbly("m" + i, cx - 40 - i * 4, cy - 16 + i * 12, cx - 62 - i * 4, cy - 22 + i * 12)} {...pen} stroke="#e63946" strokeWidth={2.5} />
          ))}
        </g>
        <text x={34} y={54} fontSize={40} fontWeight={700} fill="#222" fontFamily="'Segoe Print', 'Comic Sans MS', cursive">
          Bola menggelinding
        </text>
        <path d={wobbly("u", 34, 68, 340, 68)} {...pen} stroke="#e63946" strokeWidth={4} />
      </svg>
    </AbsoluteFill>
  );
}
