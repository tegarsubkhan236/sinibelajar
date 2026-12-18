import React, { createContext, useContext } from "react";
import type { ComponentType, CSSProperties, ReactNode } from "react";
import { Img, useCurrentFrame } from "remotion";

export type Ekspresi = "biasa" | "senang" | "kaget" | "serius" | "sedih";
export type Arah = "kiri" | "kanan";

/** The props every actor drawing takes (the contract Claude draws to). */
export type GambarProps = { bicara?: boolean; ekspresi?: Ekspresi; arah?: Arah };

export type AktorProps = { id: string; ekspresi?: Ekspresi; arah?: Arah; style?: CSSProperties };

/** One line of a scene: the actor speaks from frame `from` up to `to`, counted from the scene start. */
export type SceneLine = { actor: string; from: number; to: number };

const Speaking = createContext<readonly string[]>([]);

/**
 * Wraps one scene and tells every <Aktor> inside whether it is speaking right now, from the
 * scene's line timings. The frame is read here, at the scene's top, so a nested <Sequence>
 * in the scene does not shift the timing.
 */
export function AdeganPercakapan({ lines, children }: { lines: SceneLine[]; children: ReactNode }) {
  const frame = useCurrentFrame();
  const speaking = lines.filter((l) => frame >= l.from && frame < l.to).map((l) => l.actor);
  return <Speaking.Provider value={speaking}>{children}</Speaking.Provider>;
}

/** Builds the <Aktor id="..."/> component that scenes import from "./aktor" for one render job. */
export function makeAktor(library: Record<string, ComponentType<GambarProps>>) {
  return function Aktor({ id, ekspresi, arah, style }: AktorProps) {
    const speaking = useContext(Speaking);
    const Gambar = library[id];
    if (!Gambar) throw new Error(`Aktor ${id} tidak ada di pekerjaan render ini.`);
    return (
      <div style={{ position: "relative", width: "100%", height: "100%", ...style }}>
        <Gambar bicara={speaking.includes(id)} ekspresi={ekspresi ?? "biasa"} arah={arah ?? "kanan"} />
      </div>
    );
  };
}

/** One expression of a picture actor: the mouth closed and the mouth open (image URLs). */
export type Pose = { diam: string; bicara: string };

/**
 * Turns an actor's anime pictures into a drawing with the same props as a Claude drawing.
 * The pictures face the viewer's right; arah="kiri" mirrors them. While the actor speaks the
 * mouth opens and closes in an uneven rhythm and the body bobs a little, so a still picture
 * reads as talking. A missing expression falls back to "biasa".
 */
export function makeGambarFoto(poses: Partial<Record<Ekspresi, Pose>> & { biasa: Pose }) {
  return function GambarFoto({ bicara = false, ekspresi = "biasa", arah = "kanan" }: GambarProps) {
    const frame = useCurrentFrame();
    const pose = poses[ekspresi] ?? poses.biasa;
    // Open on most beats, with a short closed beat now and then, about 10 changes a second.
    const beat = Math.floor(frame / 3);
    const open = bicara && beat % 4 !== 3 && beat % 2 === 0;
    const bob = bicara ? Math.sin(frame / 4) * 0.6 : Math.sin(frame / 30) * 0.3;
    const picture: CSSProperties = {
      position: "absolute",
      inset: 0,
      width: "100%",
      height: "100%",
      objectFit: "contain",
      objectPosition: "bottom center",
    };
    return (
      <div
        style={{
          position: "absolute",
          inset: 0,
          transform: `translateY(${bob}%) scaleX(${arah === "kiri" ? -1 : 1})`,
          transformOrigin: "bottom center",
        }}
      >
        <Img src={pose.diam} style={{ ...picture, opacity: open ? 0 : 1 }} />
        <Img src={pose.bicara} style={{ ...picture, opacity: open ? 1 : 0 }} />
      </div>
    );
  };
}
