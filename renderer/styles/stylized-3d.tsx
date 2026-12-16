import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

// Stylized 3D (approximation): glossy gradients, soft shadows, CSS perspective on the title.
export default function Scene() {
  const frame = useCurrentFrame();
  const { fps, width, height, durationInFrames } = useVideoConfig();
  const u = Math.min(width, height) / 720;
  const last = Math.max(durationInFrames - 1, 2);
  const hit = last - 10;
  const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
  const tau = interpolate(frame, [14, hit], [0, 1], clamp);
  const t = 0.94 * tau * tau;
  const r = 22;
  const cx = 60 + 520 * t + 0.327 * r;
  const cy = 120 + 180 * t - 0.945 * r;
  const spin = ((t * 550) / r) * (180 / Math.PI);
  const rise = spring({ frame, fps, config: { damping: 12, stiffness: 90 } });
  const bump = spring({ frame: frame - hit, fps, config: { damping: 6, stiffness: 160 } });
  const squash = frame < hit ? 0 : 0.18 * (1 - bump);

  return (
    <AbsoluteFill style={{ background: "linear-gradient(160deg, #5b6cff 0%, #b06cff 100%)" }}>
      <div style={{ position: "absolute", left: 30 * u, top: 22 * u, perspective: 500 * u }}>
        <div style={{
          fontFamily: "'Arial Black', Bahnschrift, sans-serif", fontSize: 44 * u, fontWeight: 900, color: "#ffffff",
          textShadow: `0 ${2 * u}px 0 #8a8ff0, 0 ${4 * u}px 0 #6f74d8, 0 ${6 * u}px 0 #5559bd, 0 ${14 * u}px ${12 * u}px rgba(30,20,90,0.5)`,
          transform: `rotateX(${(1 - rise) * 70}deg) rotateY(-14deg)`, transformOrigin: "left bottom",
        }}>Bola menggelinding</div>
      </div>
      <svg width="100%" height="100%" viewBox="0 0 640 360" style={{ position: "absolute", left: 0, top: 0 }}>
        <defs>
          <linearGradient id="face" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#ffd98a" />
            <stop offset="1" stopColor="#f0a24a" />
          </linearGradient>
          <radialGradient id="ball" cx="0.3" cy="0.28" r="0.85">
            <stop offset="0" stopColor="#ffd0d8" />
            <stop offset="0.35" stopColor="#ff4f78" />
            <stop offset="1" stopColor="#a1194a" />
          </radialGradient>
          <filter id="blur"><feGaussianBlur stdDeviation="3.5" /></filter>
        </defs>
        <polygon points="0,140 60,140 580,320 580,350 0,350" fill="#7d4a1e" />
        <polygon points="0,120 60,120 580,300 580,328 0,328" fill="url(#face)" />
        <path d="M60 120 L580 300" stroke="#fff3cf" strokeWidth={4} strokeLinecap="round" />
        <rect x={582} y={268} width={22} height={40} rx={6} fill="#4a3b9c" />
        <ellipse cx={cx + 6} cy={cy + r + 2} rx={r} ry={5} fill="#3a1a60" opacity={0.45} filter="url(#blur)"
          transform={`rotate(19 ${cx} ${cy + r})`} />
        <g transform={`translate(${cx} ${cy + r}) rotate(19) scale(${1 + squash} ${1 - squash}) rotate(-19) translate(0 ${-r})`}>
          <g transform={`rotate(${spin})`}>
            <circle r={r} fill="url(#ball)" />
            <circle cx={9} cy={8} r={4} fill="#ffffff" opacity={0.35} />
          </g>
          <ellipse cx={-8} cy={-10} rx={7} ry={4} fill="#ffffff" opacity={0.8} transform="rotate(-35 -8 -10)" />
        </g>
      </svg>
    </AbsoluteFill>
  );
}
