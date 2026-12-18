import React from "react";
import { interpolate, useCurrentFrame } from "remotion";

export default function Aktor(props: { bicara?: boolean; ekspresi?: string; arah?: "kiri" | "kanan" }) {
  const frame = useCurrentFrame();
  const mouth = props.bicara ? interpolate(frame % 8, [0, 4, 8], [1, 7, 1]) : 1;
  const flip = props.arah === "kiri" ? "scale(-1,1) translate(-100,0)" : undefined;
  return (
    <svg width="100%" height="100%" viewBox="0 0 100 200" preserveAspectRatio="xMidYMax meet">
      <g transform={flip}>
        <rect x="30" y="80" width="40" height="90" rx="10" fill="#3b82f6" />
        <circle cx="50" cy="50" r="28" fill="#f2c9a0" />
        <circle cx="40" cy="45" r="3" fill="#222" />
        <circle cx="60" cy="45" r="3" fill="#222" />
        <ellipse cx="50" cy="63" rx="8" ry={mouth} fill="#7a2e2e" />
      </g>
    </svg>
  );
}
