import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame, useVideoConfig } from "remotion";

// Plain scene used when the AI cannot produce working code: the title and the narration text.
export default function Fallback({ title, narration }: { title: string; narration: string }) {
  const frame = useCurrentFrame();
  const { width, height, durationInFrames } = useVideoConfig();
  const unit = Math.min(width, height) / 720;
  const last = Math.max(durationInFrames - 1, 2);
  const fadeIn = interpolate(frame, [0, 12], [0, 1], { extrapolateRight: "clamp" });
  const fadeOut = interpolate(frame, [Math.max(last - 8, 0), last], [1, 0], { extrapolateLeft: "clamp" });

  return (
    <AbsoluteFill style={{ background: "#f2f5fa", color: "#1b2a4a", opacity: Math.min(fadeIn, fadeOut) }}>
      <div
        style={{
          position: "absolute",
          left: 56 * unit,
          top: 0,
          bottom: 0,
          width: 3 * unit,
          background: "#d2493f",
        }}
      />
      <div
        style={{
          position: "absolute",
          left: 96 * unit,
          right: 64 * unit,
          top: 0,
          bottom: 0,
          display: "flex",
          flexDirection: "column",
          justifyContent: "center",
          gap: 24 * unit,
          fontFamily: "Bahnschrift, 'Segoe UI', sans-serif",
        }}
      >
        <div style={{ fontSize: 56 * unit, fontWeight: 600, lineHeight: 1.15 }}>{title}</div>
        <div
          style={{
            fontSize: 30 * unit,
            lineHeight: 1.45,
            maxHeight: 8 * 30 * 1.45 * unit,
            overflow: "hidden",
            fontFamily: "'Segoe UI', sans-serif",
          }}
        >
          {narration}
        </div>
      </div>
    </AbsoluteFill>
  );
}
