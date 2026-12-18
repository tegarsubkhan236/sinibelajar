import React from "react";
import { AbsoluteFill, useVideoConfig } from "remotion";

// The text of a 3D thumbnail. The app draws it, not Claude, so every thumbnail reads the same
// way: a few heavy uppercase words, white with a thick dark outline, one word in yellow, over a
// dark gradient on the side where the scene left room (left for 16:9, top for 9:16).

const KUNING = "#ffd60a";
const FONT = "'Arial Black', Impact, Bahnschrift, 'Segoe UI', sans-serif";

/** A thick outline from stacked shadows (works for HTML text in every Chrome). */
function garisTepi(tebal: number): string {
  const langkah = 16;
  const bayangan: string[] = [];
  for (let i = 0; i < langkah; i++) {
    const sudut = (i / langkah) * Math.PI * 2;
    bayangan.push(`${(Math.cos(sudut) * tebal).toFixed(1)}px ${(Math.sin(sudut) * tebal).toFixed(1)}px 0 #0b0f1a`);
  }
  bayangan.push(`0 ${tebal * 1.6}px ${tebal * 3}px rgba(0,0,0,0.6)`);
  return bayangan.join(", ");
}

/**
 * Font size so the longest word fits the width of the text area and all words fit its height.
 * Arial Black is about 0.72 em wide per uppercase letter.
 */
export function ukuranTeks(kata: string[], lebar: number, tinggi: number): number {
  const panjang = Math.max(1, ...kata.map((k) => k.length));
  const huruf = kata.join(" ").length;
  const muatLebar = lebar / (panjang * 0.74);
  // Rough number of lines at a given size, then the size that fits the height.
  let ukuran = Math.min(muatLebar, tinggi / 1.05);
  for (let i = 0; i < 12; i++) {
    const perBaris = Math.max(1, Math.floor(lebar / (ukuran * 0.74)));
    const baris = Math.ceil(huruf / perBaris);
    if (baris * ukuran * 1.02 <= tinggi) break;
    ukuran *= 0.9;
  }
  return Math.floor(ukuran);
}

export const TeksThumbnail: React.FC<{ teks: string; sorot: string | null }> = ({ teks, sorot }) => {
  const { width, height } = useVideoConfig();
  const tegak = height > width;
  const kata = teks.trim().toUpperCase().split(/\s+/).filter(Boolean);
  const disorot = (sorot ?? "").trim().toUpperCase();
  const u = Math.min(width, height) / 720;
  const kotak = tegak
    ? { left: width * 0.06, top: height * 0.06, width: width * 0.88, height: height * 0.3 }
    : { left: width * 0.05, top: height * 0.12, width: width * 0.47, height: height * 0.76 };
  const ukuran = Math.min(ukuranTeks(kata, kotak.width, kotak.height), (tegak ? 150 : 170) * u);
  return (
    <AbsoluteFill>
      <AbsoluteFill
        style={{
          background: tegak
            ? "linear-gradient(180deg, rgba(8,12,24,0.78) 0%, rgba(8,12,24,0.45) 30%, rgba(8,12,24,0) 46%)"
            : "linear-gradient(90deg, rgba(8,12,24,0.8) 0%, rgba(8,12,24,0.5) 42%, rgba(8,12,24,0) 62%)",
        }}
      />
      <div
        style={{
          position: "absolute",
          ...kotak,
          display: "flex",
          alignItems: "center",
          justifyContent: tegak ? "center" : "flex-start",
        }}
      >
        <div
          style={{
            fontFamily: FONT,
            fontWeight: 900,
            fontSize: ukuran,
            lineHeight: 1.02,
            letterSpacing: -0.5 * u,
            color: "#ffffff",
            textAlign: tegak ? "center" : "left",
            textShadow: garisTepi(Math.max(3, ukuran * 0.06)),
            wordBreak: "keep-all",
          }}
        >
          {kata.map((k, i) => (
            <React.Fragment key={i}>
              <span style={{ color: disorot && k.replace(/[^\p{L}\p{N}]/gu, "") === disorot.replace(/[^\p{L}\p{N}]/gu, "") ? KUNING : undefined }}>
                {k}
              </span>
              {i < kata.length - 1 ? " " : null}
            </React.Fragment>
          ))}
        </div>
      </div>
    </AbsoluteFill>
  );
};
