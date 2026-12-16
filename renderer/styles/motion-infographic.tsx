import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

// Motion infographic: a small diagram next to a panel of bars and counting numbers.
export default function Scene() {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const last = Math.max(durationInFrames - 1, 2);
  const pop = (start: number) => spring({ frame: frame - start, fps, config: { damping: 18 } });
  const tau = interpolate(frame, [16, last - 8], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const t = 0.9 * tau * tau;
  const r = 16;
  const cx = 30 + 300 * t + 0.371 * r;
  const cy = 110 + 120 * t - 0.928 * r;
  const spin = ((t * 323) / r) * (180 / Math.PI);
  const row = (y: number, label: string, value: string, share: number, color: string, start: number) => (
    <g opacity={pop(start)} transform={`translate(0 ${(1 - pop(start)) * 14})`}>
      <text x={390} y={y} fontSize={14} fill="#94a3b8" fontFamily="Bahnschrift, 'Segoe UI', sans-serif">{label}</text>
      <text x={390} y={y + 32} fontSize={28} fontWeight={700} fill="#e2e8f0" fontFamily="Bahnschrift, 'Segoe UI', sans-serif"
        style={{ fontVariantNumeric: "tabular-nums" }}>{value}</text>
      <rect x={390} y={y + 44} width={200} height={10} rx={5} fill="#334155" />
      <rect x={390} y={y + 44} width={200 * share} height={10} rx={5} fill={color} />
    </g>
  );

  return (
    <AbsoluteFill style={{ background: "#0f172a" }}>
      <svg width="100%" height="100%" viewBox="0 0 640 360">
        <text x={30} y={56} fontSize={34} fontWeight={800} fill="#e2e8f0" fontFamily="Bahnschrift, 'Segoe UI', sans-serif">
          Bola menggelinding
        </text>
        <rect x={30} y={68} width={120 * pop(3)} height={5} rx={2.5} fill="#38bdf8" />
        <polygon points="30,110 330,230 330,300 30,300" fill="#1e293b" />
        <path d="M30 110 L330 230" stroke="#34d399" strokeWidth={3} strokeLinecap="round" />
        <path d={`M30 110 L${cx - 0.371 * r} ${cy + 0.928 * r}`} stroke="#fbbf24" strokeWidth={2} strokeDasharray="4 6" />
        <g transform={`translate(${cx} ${cy}) rotate(${spin})`}>
          <circle r={r} fill="#fbbf24" />
          <path d={`M0 0 L${r - 3} 0`} stroke="#0f172a" strokeWidth={3} strokeLinecap="round" />
        </g>
        <rect x={364} y={90 + (1 - pop(4)) * 20} width={240} height={190} rx={14} fill="#1e293b" opacity={pop(4)} />
        {row(122, "Kecepatan", `${(4.9 * tau).toFixed(1)} m/s`, tau, "#38bdf8", 8)}
        {row(202, "Jarak", `${(2.6 * tau * tau).toFixed(1)} m`, tau * tau, "#fbbf24", 14)}
      </svg>
    </AbsoluteFill>
  );
}
