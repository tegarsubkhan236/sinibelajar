import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

// Flat design: solid fills and simple geometric shapes. No outlines, gradients or shadows.
export default function Scene() {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const last = Math.max(durationInFrames - 1, 2);
  const pop = (start: number) => spring({ frame: frame - start, fps, config: { damping: 14 } });
  const tau = interpolate(frame, [16, last - 8], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const t = 0.86 * tau * tau; // the ball speeds up: distance grows with time squared
  const r = 22;
  const cx = 60 + 520 * t + 0.327 * r; // a point on the slope plus the normal times the radius
  const cy = 120 + 180 * t - 0.945 * r;
  const spin = ((t * 550) / r) * (180 / Math.PI);
  const title = pop(2);

  return (
    <AbsoluteFill style={{ background: "#f4f1ea" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        <circle cx={540} cy={70} r={34 * (0.8 + 0.2 * pop(0))} fill="#ffd166" />
        <polygon points="0,150 90,150 90,170 0,170" fill="#e9e3d3" transform={`translate(${440 - 40 * pop(6)} 10)`} />
        <polygon points="0,120 60,120 580,300 580,360 0,360" fill="#06d6a0" />
        <polygon points="0,318 640,318 640,360 0,360" fill="#264653" />
        <polygon points="580,300 640,300 640,318 580,318" fill="#118ab2" />
        <text
          x={32}
          y={54 + 30 * (1 - title)}
          fontSize={40}
          fontWeight={800}
          fill="#264653"
          fontFamily="Bahnschrift, 'Segoe UI', sans-serif"
        >
          Bola menggelinding
        </text>
        <rect x={32} y={66} width={150 * pop(6)} height={8} rx={4} fill="#ff6b6b" />
        <g transform={`translate(${cx} ${cy}) rotate(${spin})`}>
          <circle r={r} fill="#ff6b6b" />
          <path d={`M${-r} 0 A${r} ${r} 0 0 1 ${r} 0 Z`} fill="#ffd166" />
          <rect x={-5} y={-5} width={10} height={10} fill="#264653" />
        </g>
      </svg>
    </AbsoluteFill>
  );
}
