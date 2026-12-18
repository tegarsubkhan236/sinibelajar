import React from "react";
import { AbsoluteFill, spring, useCurrentFrame, useVideoConfig } from "remotion";

export type Potongan = { teks: string; from: number; to: number };

// The big yellow word-by-word captions the app puts over every scene (pieces from teks-kata.mjs).
export const TeksKata: React.FC<{ potongan: Potongan[]; children: React.ReactNode }> = ({ potongan, children }) => {
  const frame = useCurrentFrame();
  const { width, height, fps } = useVideoConfig();
  const u = Math.min(width, height) / 720;
  const kini = potongan.find((p) => frame >= p.from && frame < p.to);
  const pop = kini ? spring({ frame: frame - kini.from, fps, config: { damping: 14, stiffness: 220 }, durationInFrames: 6 }) : 0;
  return (
    <AbsoluteFill>
      {children}
      {kini ? (
        <div
          style={{
            position: "absolute",
            left: 24 * u,
            right: 24 * u,
            top: height * (height > width ? 0.68 : 0.76),
            textAlign: "center",
            color: "#ffd21f",
            fontFamily: "'Segoe UI Black', 'Arial Black', 'Segoe UI', Arial, sans-serif",
            fontWeight: 900,
            fontSize: 52 * u,
            lineHeight: 1.1,
            WebkitTextStroke: `${7 * u}px #0b0b0b`,
            paintOrder: "stroke fill",
            textShadow: `0 ${4 * u}px ${10 * u}px rgba(0,0,0,0.55)`,
            transform: `scale(${0.82 + 0.18 * pop})`,
          }}
        >
          {kini.teks}
        </div>
      ) : null}
    </AbsoluteFill>
  );
};
