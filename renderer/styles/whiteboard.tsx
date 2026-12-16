import React from "react";
import { AbsoluteFill, interpolate, random, useCurrentFrame, useVideoConfig } from "remotion";

// Whiteboard: marker strokes that draw themselves (dash offset) with a slight hand wobble.
export default function Scene() {
  const frame = useCurrentFrame();
  const { durationInFrames } = useVideoConfig();
  const last = Math.max(durationInFrames - 1, 2);
  const step = Math.floor(frame / 4); // the wobble re-rolls about 8 times a second
  const wob = (key: string, amp: number) => (random(key + step) - 0.5) * amp;
  const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
  const line = (pts: string[], a: number, b: number, color: string, w: number) => (
    <path
      d={"M" + pts.join(" L")}
      fill="none"
      stroke={color}
      strokeWidth={w}
      strokeLinecap="round"
      strokeLinejoin="round"
      pathLength={1}
      strokeDasharray={1}
      strokeDashoffset={interpolate(frame, [a, b], [1, 0], clamp)}
    />
  );
  const tau = interpolate(frame, [38, last - 8], [0, 1], clamp);
  const t = 0.86 * tau * tau;
  const r = 22;
  const cx = 60 + 520 * t + 0.327 * r;
  const cy = 120 + 180 * t - 0.945 * r;
  const spin = ((t * 550) / r) * (180 / Math.PI);
  const slope = [0, 1, 2, 3, 4, 5, 6].map((i) => `${60 + (520 * i) / 6},${120 + (180 * i) / 6 + wob("s" + i, 3)}`);
  const base = [`60,${120 + wob("b", 3)}`, `60,300`, `${300},${300 + wob("c", 3)}`, `580,300`, `580,${300 + wob("d", 3)}`];
  const ring = Array.from({ length: 21 }, (_, k) => {
    const a = (2 * Math.PI * (k % 20)) / 20;
    const rr = r + wob("c" + (k % 20), 2.5);
    return `${cx + rr * Math.cos(a)},${cy + rr * Math.sin(a)}`;
  });
  const under = [`34,${68 + wob("u0", 2)}`, `120,${70 + wob("u1", 2)}`, `210,${67 + wob("u2", 2)}`, `330,${69 + wob("u3", 2)}`];

  return (
    <AbsoluteFill style={{ background: "#fafafa" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        <rect x={6} y={6} width={628} height={348} rx={6} fill="none" stroke="#c9ced3" strokeWidth={8} />
        <text x={34} y={54} fontSize={40} fontWeight={700} fill="#222" fontFamily="'Segoe Print', 'Comic Sans MS', cursive">
          Bola menggelinding
        </text>
        {line(under, 2, 14, "#d63b3b", 4)}
        {line(slope, 6, 24, "#222", 4)}
        {line(base, 18, 34, "#222", 4)}
        {line(ring, 26, 38, "#2b6fd6", 4)}
        <g transform={`rotate(${spin} ${cx} ${cy})`} opacity={interpolate(frame, [36, 40], [0, 1], clamp)}>
          <path d={`M${cx - r + 4} ${cy} L${cx + r - 4} ${cy} M${cx} ${cy - r + 4} L${cx} ${cy + r - 4}`} stroke="#2b6fd6" strokeWidth={3} strokeLinecap="round" />
        </g>
        <g stroke="#d63b3b" strokeWidth={3} strokeLinecap="round" opacity={interpolate(tau, [0.1, 0.3], [0, 1], clamp)}>
          {[-10, 0, 10].map((o) => (
            <path key={o} d={`M${cx - 44 - o},${cy - 14 + o * 1.2} l-${20 + wob("m" + o, 6)},-7`} />
          ))}
        </g>
      </svg>
    </AbsoluteFill>
  );
}
