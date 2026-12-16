import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

// Cartoon: thick dark outlines, bright colours, squash and stretch, a bouncy title.
export default function Scene() {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const last = Math.max(durationInFrames - 1, 2);
  const hit = last - 10; // the ball reaches the stopper here
  const at = (f: number) => {
    const tau = interpolate(f, [16, hit], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
    return 0.94 * tau * tau;
  };
  const t = at(frame);
  const speed = (at(frame + 1) - at(frame)) * 550; // pixels per frame
  const land = spring({ frame: frame - hit, fps, config: { damping: 4, stiffness: 170 } });
  const k = frame < hit ? Math.min(speed * 0.02, 0.35) : -0.25 * (1 - land); // stretch, then squash
  const r = 22;
  const cx = 60 + 520 * t + 0.327 * r;
  const cy = 120 + 180 * t - 0.945 * r;
  const spin = ((t * 550) / r) * (180 / Math.PI);
  const title = spring({ frame, fps, config: { damping: 6, stiffness: 140 } });
  const ink = { stroke: "#1d1d2b", strokeWidth: 5, strokeLinejoin: "round" as const };

  return (
    <AbsoluteFill style={{ background: "#8fd3ff" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        <g {...ink} fill="#ffffff" transform="translate(430 40)">
          <path d="M0 40 Q-6 14 22 18 Q34 -6 62 14 Q92 8 90 40 Z" />
        </g>
        <polygon points="0,120 60,120 580,300 580,340 0,340" fill="#5fc95f" {...ink} />
        <path d="M60 120 L580 300" stroke="#a6ec6f" strokeWidth={7} strokeLinecap="round" />
        <rect x={582} y={266} width={20} height={40} rx={4} fill="#c98b4b" {...ink} />
        <g transform={`translate(32 ${72 - 10 * (1 - title)}) rotate(${-3 * title})`}>
          <text fontSize={42} fontWeight={900} fontFamily="'Arial Black', Bahnschrift, sans-serif"
            fill="#ffd23f" stroke="#1d1d2b" strokeWidth={9} strokeLinejoin="round" paintOrder="stroke">
            Bola menggelinding
          </text>
        </g>
        <g transform={`translate(${cx} ${cy}) rotate(19) scale(${1 + k} ${1 / (1 + k)}) rotate(-19)`}>
          <circle r={r} fill="#ff4d4d" {...ink} />
          <g transform={`rotate(${spin})`} fill="#ffffff">
            {[0, 120, 240].map((a) => (
              <circle key={a} cx={11 * Math.cos((a * Math.PI) / 180)} cy={11 * Math.sin((a * Math.PI) / 180)} r={4.5} />
            ))}
          </g>
        </g>
      </svg>
    </AbsoluteFill>
  );
}
