import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame, useVideoConfig } from "remotion";

// Pixel art: everything is a rect on an 8 px grid, crisp edges, motion stepped at 10 fps.
const P = 8;
const BALL = ["..XX..", ".XXXX.", "XXXXXX", "XXXXXX", ".XXXX.", "..XX.."];
const RING = [[2, 0], [3, 0], [4, 1], [4, 2], [3, 3], [2, 3], [1, 2], [1, 1]];

export default function Scene() {
  const rawFrame = useCurrentFrame();
  const { durationInFrames } = useVideoConfig();
  const frame = Math.floor(rawFrame / 3) * 3;
  const last = Math.max(durationInFrames - 1, 2);
  const tau = interpolate(frame, [16, last - 8], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const t = 0.86 * tau * tau;
  const snap = (v: number) => Math.round(v / P) * P;
  const bx = snap(60 + 520 * t + 0.327 * 24 - 24);
  const by = snap(120 + 180 * t - 0.945 * 24 - 24);
  const spot = RING[Math.floor(frame / 3) % RING.length];
  const letters = Math.min(18, Math.floor(frame / 2) + 1);
  const title = "Bola menggelinding".slice(0, letters);
  const surface = (col: number) => (col * P < 56 ? 120 : snap(120 + (col * P + P / 2 - 60) * (180 / 520)));

  return (
    <AbsoluteFill style={{ background: "#5fcde4" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360" shapeRendering="crispEdges">
        <rect x={496} y={48} width={48} height={48} fill="#ffe66d" />
        <rect x={504} y={40} width={32} height={8} fill="#ffe66d" />
        <rect x={504} y={96} width={32} height={8} fill="#ffe66d" />
        {Array.from({ length: 80 }, (_, c) => (
          <g key={c}>
            <rect x={c * P} y={surface(c)} width={P} height={P} fill="#6abe30" />
            <rect x={c * P} y={surface(c) + P} width={P} height={360 - surface(c) - P} fill="#8a5a2b" />
          </g>
        ))}
        <text x={34} y={76} fontSize={36} fontWeight={700} fill="#222034" fontFamily="'Courier New', monospace" letterSpacing={2}
          transform="translate(3 3)">{title}</text>
        <text x={34} y={76} fontSize={36} fontWeight={700} fill="#ffffff" fontFamily="'Courier New', monospace" letterSpacing={2}>
          {title}
        </text>
        {BALL.map((row, y) =>
          [...row].map((ch, x) =>
            ch === "X" ? (
              <rect key={`${x}-${y}`} x={bx + x * P} y={by + y * P} width={P} height={P}
                fill={x === spot[0] && y === spot[1] ? "#fbf236" : "#d95763"} />
            ) : null,
          ),
        )}
      </svg>
    </AbsoluteFill>
  );
}
