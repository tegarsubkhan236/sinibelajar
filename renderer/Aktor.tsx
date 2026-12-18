import React, { createContext, useContext } from "react";
import type { ComponentType, CSSProperties, ReactNode } from "react";
import { useCurrentFrame } from "remotion";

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
