import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame, useVideoConfig } from "remotion";

// Realistic (semi-realistic): layered gradients, soft shadows, depth blur from SVG filters.
export default function Scene() {
  const frame = useCurrentFrame();
  const { durationInFrames } = useVideoConfig();
  const last = Math.max(durationInFrames - 1, 2);
  const hit = last - 10;
  const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
  const tau = interpolate(frame, [14, hit], [0, 1], clamp);
  const t = 0.94 * tau * tau;
  const r = 22;
  const cx = 60 + 520 * t + 0.327 * r;
  const cy = 120 + 180 * t - 0.945 * r;
  const spin = ((t * 550) / r) * (180 / Math.PI);
  const fade = interpolate(frame, [0, 14], [0.2, 1], clamp);
  const settle = interpolate(frame, [hit, last], [1, 0], clamp);

  return (
    <AbsoluteFill style={{ background: "#cfd8e0" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        <defs>
          <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#6f9ccf" />
            <stop offset="1" stopColor="#dfe7ee" />
          </linearGradient>
          <linearGradient id="ground" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#7d8f5a" />
            <stop offset="1" stopColor="#3f4b2c" />
          </linearGradient>
          <radialGradient id="ball" cx="0.35" cy="0.3" r="0.8">
            <stop offset="0" stopColor="#f6a79b" />
            <stop offset="0.45" stopColor="#c8402f" />
            <stop offset="1" stopColor="#4a120d" />
          </radialGradient>
          <filter id="far"><feGaussianBlur stdDeviation="5" /></filter>
          <filter id="soft"><feGaussianBlur stdDeviation="4" /></filter>
        </defs>
        <rect width={640} height={360} fill="url(#sky)" />
        <g filter="url(#far)" opacity={0.8}>
          <polygon points="0,150 120,70 230,140 360,60 500,140 640,90 640,200 0,200" fill="#7f95ad" />
        </g>
        <polygon points="0,120 60,120 580,300 580,340 0,340" fill="url(#ground)" />
        <path d="M60 120 L580 300" stroke="#b6c58f" strokeWidth={3} opacity={0.7} />
        <rect x={582} y={268} width={20} height={40} fill="#8a6a46" />
        <rect x={582} y={268} width={5} height={40} fill="#b8946a" />
        <g filter="url(#soft)" opacity={0.55}>
          <ellipse cx={cx + 8} cy={cy + r - 4} rx={r * 1.1} ry={6} fill="#1a1d10" transform={`rotate(19 ${cx} ${cy + r})`} />
        </g>
        <g transform={`translate(${cx} ${cy}) rotate(${spin})`}>
          <circle r={r} fill="url(#ball)" />
          <circle cx={-8} cy={-9} r={4} fill="#ffffff" opacity={0.5} />
        </g>
        <g opacity={fade}>
          <text x={34} y={74} fontSize={40} fontWeight={700} fill="#101820" opacity={0.35}
            fontFamily="Georgia, 'Times New Roman', serif" transform="translate(2 3)">Bola menggelinding</text>
          <text x={34} y={74} fontSize={40} fontWeight={700} fill="#ffffff"
            fontFamily="Georgia, 'Times New Roman', serif">Bola menggelinding</text>
        </g>
        <rect width={640} height={360} fill="#000000" opacity={0.08 * settle} />
      </svg>
    </AbsoluteFill>
  );
}
