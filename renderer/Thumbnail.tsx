import React from "react";
import { AbsoluteFill, Img, staticFile } from "remotion";

// Fixed thumbnail template: a frame of the video under a dark wash, the title in big letters
// beside a red margin line, and a yellow pencil underline. Same notebook look as the app.
function titleSize(length: number): number {
  if (length <= 24) return 118;
  if (length <= 40) return 100;
  if (length <= 60) return 84;
  if (length <= 80) return 72;
  return 62;
}

export default function Thumbnail({ title, background }: { title: string; background: string | null }) {
  const text = title.trim();
  return (
    <AbsoluteFill style={{ background: "#f2f5fa", fontFamily: "Bahnschrift, 'Segoe UI', sans-serif" }}>
      {background && (
        <Img src={staticFile(background)} style={{ position: "absolute", width: "100%", height: "100%", objectFit: "cover" }} />
      )}
      <AbsoluteFill
        style={{
          background: background
            ? "linear-gradient(90deg, rgba(14,22,42,0.93) 0%, rgba(14,22,42,0.82) 55%, rgba(14,22,42,0.45) 100%)"
            : "#1b2a4a",
        }}
      />
      <div style={{ position: "absolute", left: 64, top: 0, bottom: 0, width: 6, background: "#d2493f" }} />
      <div
        style={{
          position: "absolute",
          left: 108,
          top: 48,
          padding: "6px 18px",
          background: "#f2f5fa",
          color: "#1b2a4a",
          fontSize: 30,
          fontWeight: 700,
          borderRadius: 6,
        }}
      >
        SiniBelajar
      </div>
      <div
        style={{
          position: "absolute",
          left: 108,
          right: 72,
          top: 120,
          bottom: 72,
          display: "flex",
          flexDirection: "column",
          justifyContent: "center",
        }}
      >
        <div
          style={{
            color: "#ffffff",
            fontSize: titleSize(text.length),
            fontWeight: 800,
            lineHeight: 1.1,
            letterSpacing: -1,
            display: "-webkit-box",
            WebkitLineClamp: 4,
            WebkitBoxOrient: "vertical",
            overflow: "hidden",
            textShadow: "0 4px 18px rgba(0,0,0,0.55)",
          }}
        >
          {text}
        </div>
        <div style={{ marginTop: 28, width: 220, height: 14, background: "#ffd84d", borderRadius: 7 }} />
      </div>
    </AbsoluteFill>
  );
}
