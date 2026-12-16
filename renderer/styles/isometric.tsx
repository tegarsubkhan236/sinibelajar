import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

// Isometric: every shape is placed by one 2:1 projection helper from (x, y, z) world coordinates.
const iso = (x: number, y: number, z: number): [number, number] => [220 + x - y, 150 + (x + y) / 2 - z];
const poly = (pts: [number, number, number][]) => pts.map((p) => iso(...p).join(",")).join(" ");

export default function Scene() {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const last = Math.max(durationInFrames - 1, 2);
  const hit = last - 10;
  const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
  const tau = interpolate(frame, [14, hit], [0, 1], clamp);
  const x = 250 * 0.94 * tau * tau;
  const zTop = (px: number) => 100 - 0.385 * px;
  const r = 16;
  const [bx, by] = iso(x, 40, zTop(x) + r * 1.1);
  const [sx, sy] = iso(x, 40, zTop(x));
  const rise = spring({ frame, fps, config: { damping: 14, stiffness: 100 } });
  const pop = spring({ frame: frame - hit, fps, config: { damping: 6, stiffness: 180 } });
  const spin = x * (180 / Math.PI) / r;

  return (
    <AbsoluteFill style={{ background: "#e9f1f7" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        <polygon points={poly([[-40, -40, -22], [300, -40, -22], [300, 120, -22], [-40, 120, -22]])} fill="#cfdbe6" />
        <polygon points={poly([[0, 0, 100], [260, 0, 0], [260, 80, 0], [0, 80, 100]])} fill="#4fa3d1" />
        <polygon points={poly([[0, 80, 100], [260, 80, 0], [260, 80, -20], [0, 80, -20]])} fill="#2c6e91" />
        <polygon points={poly([[262, 10, 0], [282, 10, 0], [282, 70, 0], [262, 70, 0]])} fill="#f2b84b" />
        <polygon points={poly([[262, 10, 30], [282, 10, 30], [282, 70, 30], [262, 70, 30]])} fill="#ffd77a" />
        <polygon points={poly([[262, 70, 0], [282, 70, 0], [282, 70, 30], [262, 70, 30]])} fill="#c4902c" />
        <polygon points={poly([[282, 10, 0], [282, 70, 0], [282, 70, 30], [282, 10, 30]])} fill="#a87a22" />
        <ellipse cx={sx + 4} cy={sy + 3} rx={r * 1.1} ry={r * 0.55} fill="#0b2a3a" opacity={0.3} />
        <g transform={`translate(${bx} ${by - 6 * (frame >= hit ? 1 - pop : 0)})`}>
          <circle r={r} fill="#e8574a" />
          <g transform={`rotate(${spin})`}><path d={`M0 ${-r} A${r} ${r} 0 0 1 0 ${r} Z`} fill="#c43a3a" /></g>
          <circle cx={-5} cy={-6} r={3.5} fill="#ffffff" opacity={0.7} />
        </g>
        <text x={24} y={338 - 8 * (1 - rise)} fontSize={30} fontWeight={900} fill="#1f5470" opacity={rise}
          fontFamily="'Arial Black', Bahnschrift, sans-serif">Bola menggelinding</text>
      </svg>
    </AbsoluteFill>
  );
}
