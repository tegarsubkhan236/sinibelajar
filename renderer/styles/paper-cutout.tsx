import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

// Paper cutout: layered paper shapes, each with an offset shadow, slight tilt, motion at about 10 fps.
export default function Scene() {
  const rawFrame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const frame = Math.floor(rawFrame / 3) * 3; // stepped: the paper "jumps" between poses
  const last = Math.max(durationInFrames - 1, 2);
  const slide = (start: number) => 1 - spring({ frame: frame - start, fps, config: { damping: 16 } });
  const tau = interpolate(frame, [18, last - 8], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const t = 0.86 * tau * tau;
  const r = 22;
  const cx = 60 + 520 * t + 0.327 * r;
  const cy = 120 + 180 * t - 0.945 * r;
  const spin = ((t * 550) / r) * (180 / Math.PI);
  const cut = (d: string, fill: string, tilt: number, dy: number, pivot = "320 180") => (
    <g transform={`translate(0 ${dy}) rotate(${tilt} ${pivot})`}>
      <path d={d} fill="#000" opacity={0.22} transform="translate(4 5)" />
      <path d={d} fill={fill} />
    </g>
  );

  return (
    <AbsoluteFill style={{ background: "#e8d5b0" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        {cut("M-20 230 L120 170 L260 220 L400 160 L520 215 L660 170 L660 380 L-20 380Z", "#264653", 0, 60 * slide(0))}
        {cut("M-20 120 L60 120 L580 300 L580 330 L-20 330Z", "#2a9d8f", -0.6, 80 * slide(3))}
        {cut("M60 120 L580 300 L580 312 L60 132Z", "#8ab17d", -0.6, 80 * slide(6))}
        {cut("M0 0 H280 V50 H0Z", "#fefae0", -2, 0, "140 25")}
        <text
          x={16}
          y={34}
          fontSize={30}
          fontWeight={800}
          fill="#264653"
          fontFamily="Bahnschrift, 'Segoe UI', sans-serif"
          transform={`translate(${-300 * slide(9)} 0)`}
        >
          Bola menggelinding
        </text>
        <g transform={`translate(${cx} ${cy + 80 * slide(6)})`}>
          <circle cx={4} cy={5} r={r} fill="#000" opacity={0.22} />
          <g transform={`rotate(${spin})`}>
            <circle r={r} fill="#e76f51" />
            <path d="M-13 0 A13 13 0 0 1 13 0Z" fill="#fefae0" />
            <circle r={4} fill="#f4a261" />
          </g>
        </g>
      </svg>
    </AbsoluteFill>
  );
}
