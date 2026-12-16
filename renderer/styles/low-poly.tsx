import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame, useVideoConfig } from "remotion";

// Low Poly: everything is flat-shaded triangles; each face has its own shade.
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
  const grow = interpolate(frame, [0, 18], [0.6, 1], clamp);
  const shades = ["#ff9a8a", "#e8574a", "#c43a3a", "#f27766", "#a82d36", "#d9483f", "#ff8573", "#b8343b"];
  const pt = (i: number, k: number) => {
    const a = (i * Math.PI) / 4;
    return `${(r * k * Math.cos(a)).toFixed(1)},${(r * k * Math.sin(a)).toFixed(1)}`;
  };
  const face = (points: string, fill: string, key: string) => <polygon key={key} points={points} fill={fill} />;

  return (
    <AbsoluteFill style={{ background: "#1f3a4d" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        {face("0,0 640,0 320,150", "#274b63", "s1")}
        {face("0,0 320,150 0,200", "#2d566f", "s2")}
        {face("640,0 640,190 320,150", "#1b3446", "s3")}
        {face("0,120 60,120 200,168 0,230", "#4a9d86", "g1")}
        {face("0,230 200,168 250,300 0,340", "#368272", "g2")}
        {face("200,168 380,231 250,300", "#3f8f7a", "g3")}
        {face("380,231 580,300 480,340 250,300", "#2f7566", "g4")}
        {face("0,340 250,300 480,340", "#2a6a5c", "g5")}
        {face("480,340 580,300 580,340", "#245c50", "g6")}
        {face("60,120 200,168 150,125", "#6bc2a8", "g7")}
        <rect x={582} y={266} width={20} height={40} fill="#d9a441" />
        <polygon points="582,266 602,266 592,286" fill="#f2c45f" />
        <g transform={`translate(34 ${72 - 8 * (1 - grow)}) scale(${grow})`}>
          <text fontSize={40} fontWeight={900} fill="#0f2230" transform="translate(2 3)" fontFamily="'Arial Black', Bahnschrift, sans-serif">Bola menggelinding</text>
          <text fontSize={40} fontWeight={900} fill="#ffe29a" fontFamily="'Arial Black', Bahnschrift, sans-serif">Bola menggelinding</text>
        </g>
        <g transform={`translate(${cx} ${cy}) rotate(${spin})`}>
          {shades.map((c, i) => face(`0,0 ${pt(i, 1)} ${pt(i + 1, 1)}`, c, `o${i}`))}
          {shades.map((c, i) => (
            <polygon key={`i${i}`} points={`${pt(i, 0.5)} ${pt(i + 1, 0.5)} 0,0`} fill={shades[(i + 3) % 8]} opacity={0.5} />
          ))}
        </g>
      </svg>
    </AbsoluteFill>
  );
}
