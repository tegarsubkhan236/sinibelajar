import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame, useVideoConfig } from "remotion";

// Notebook page: red margin line, pencil highlight, a hand-drawn arrow between two ideas.
export default function Scene() {
  const frame = useCurrentFrame();
  const { width, height, durationInFrames } = useVideoConfig();
  const u = Math.min(width, height) / 720;
  const last = Math.max(durationInFrames - 1, 2);
  const fadeIn = interpolate(frame, [0, 12], [0, 1], { extrapolateRight: "clamp" });
  const fadeOut = interpolate(frame, [Math.max(last - 8, 0), last], [1, 0], { extrapolateLeft: "clamp" });
  const appear = (start: number) =>
    interpolate(frame, [start, start + 14], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const draw = interpolate(frame, [20, 44], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const box = (label: string, start: number) => (
    <div
      style={{
        opacity: appear(start),
        transform: `translateY(${(1 - appear(start)) * 16 * u}px)`,
        border: `${3 * u}px solid #1b2a4a`,
        borderRadius: 12 * u,
        padding: `${16 * u}px ${28 * u}px`,
        fontSize: 34 * u,
        fontWeight: 600,
      }}
    >
      {label}
    </div>
  );

  return (
    <AbsoluteFill style={{ background: "#f2f5fa", color: "#1b2a4a", opacity: Math.min(fadeIn, fadeOut) }}>
      <div style={{ position: "absolute", left: 56 * u, top: 0, bottom: 0, width: 3 * u, background: "#d2493f" }} />
      <div
        style={{
          position: "absolute",
          left: 96 * u,
          right: 64 * u,
          top: 0,
          bottom: 0,
          display: "flex",
          flexDirection: "column",
          justifyContent: "center",
          gap: 36 * u,
          fontFamily: "Bahnschrift, 'Segoe UI', sans-serif",
        }}
      >
        <div style={{ fontSize: 56 * u, fontWeight: 600, lineHeight: 1.15 }}>
          <span style={{ background: `linear-gradient(transparent 55%, #ffd84d 55%) 0 0 / ${appear(6) * 100}% 100% no-repeat` }}>
            Air berubah wujud
          </span>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 20 * u }}>
          {box("Es", 14)}
          <svg width={120 * u} height={30 * u} viewBox="0 0 120 30">
            <path d="M4 15 L112 15 M98 4 L112 15 L98 26" fill="none" stroke="#1b2a4a" strokeWidth={3}
              strokeLinecap="round" strokeLinejoin="round" pathLength={1} strokeDasharray={1} strokeDashoffset={1 - draw} />
          </svg>
          {box("Air", 30)}
        </div>
      </div>
    </AbsoluteFill>
  );
}
