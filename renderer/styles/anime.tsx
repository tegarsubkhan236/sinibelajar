import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

// Anime (approximation): thick outlines, two-tone cel shading, speed lines, a sharp title swipe.
export default function Scene() {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const last = Math.max(durationInFrames - 1, 2);
  const hit = last - 10;
  const at = (f: number) => {
    const tau = interpolate(f, [14, hit], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
    return 0.94 * tau * tau;
  };
  const t = at(frame);
  const speed = (at(frame + 1) - at(frame)) * 550;
  const r = 22;
  const cx = 60 + 520 * t + 0.327 * r;
  const cy = 120 + 180 * t - 0.945 * r;
  const spin = ((t * 550) / r) * (180 / Math.PI);
  const swipe = interpolate(frame, [0, 12], [-420, 0], { extrapolateRight: "clamp" });
  const pop = spring({ frame: frame - hit, fps, config: { damping: 8, stiffness: 200 } });
  const ink = { stroke: "#1b1b2f", strokeWidth: 4, strokeLinejoin: "round" as const };
  const lines = [-14, -4, 6, 16].map((o, i) => ({ o, len: Math.min(speed * 9, 70) * (0.7 + 0.1 * i) }));

  return (
    <AbsoluteFill style={{ background: "#7cc4ff" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        <rect width={640} height={170} fill="#ffc6a8" />
        <polygon points="0,170 640,170 640,360 0,360" fill="#7cc4ff" />
        <circle cx={520} cy={64} r={30} fill="#fff6d6" {...ink} />
        <polygon points="0,120 60,120 580,300 580,340 0,340" fill="#4fa06a" {...ink} />
        <polygon points="0,225 0,340 580,340 580,320 330,230" fill="#357a4f" />
        <path d="M60 120 L580 300" stroke="#a6ecb0" strokeWidth={5} strokeLinecap="round" />
        <rect x={582} y={266} width={20} height={40} rx={3} fill="#b07a4a" {...ink} />
        <g transform={`translate(${swipe} 0)`}>
          <polygon points="20,34 480,34 466,84 6,84" fill="#1b1b2f" />
          <text x={34} y={72} fontSize={40} fontWeight={900} fontStyle="italic" fill="#ffffff"
            fontFamily="'Arial Black', Bahnschrift, sans-serif">Bola menggelinding</text>
        </g>
        <g transform={`translate(${cx} ${cy}) rotate(19)`}>
          {frame < hit && speed > 0.15 && lines.map((l) => (
            <line key={l.o} x1={-r - 4} y1={l.o} x2={-r - 4 - l.len} y2={l.o} stroke="#ffffff" strokeWidth={3} strokeLinecap="round" />
          ))}
        </g>
        <g transform={`translate(${cx} ${cy}) scale(${1 + 0.15 * (1 - pop) * (frame >= hit ? 1 : 0)})`}>
          <circle r={r} fill="#ff6b6b" />
          <g transform={`rotate(${spin})`} fill="#ffffff">
            <circle cx={-9} cy={4} r={4} />
          </g>
          <path d="M8 -19 A22 22 0 0 1 8 19 A14 22 0 0 0 8 -19 Z" fill="#e23d52" />
          <path d="M-14 -10 Q-8 -17 0 -18" stroke="#ffffff" strokeWidth={4} fill="none" strokeLinecap="round" />
          <circle r={r} fill="none" {...ink} />
        </g>
      </svg>
    </AbsoluteFill>
  );
}
