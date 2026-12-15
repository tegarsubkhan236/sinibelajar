import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame } from "remotion";

export default function Scene() {
  const frame = useCurrentFrame();
  const r = interpolate(frame, [0, 30], [10, 120], { extrapolateRight: "clamp" });
  return (
    <AbsoluteFill style={{ background: "#fff" }}>
      <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 400" width="100%" height="100%">
        <circle cx="200" cy="200" r={r} fill="#2e8b6a" />
      </svg>
    </AbsoluteFill>
  );
}
