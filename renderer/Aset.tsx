import React from "react";
import type { CSSProperties } from "react";
import { Lottie } from "@remotion/lottie";
import type { LottieAnimationData } from "@remotion/lottie";
import { Sequence } from "remotion";

export type AsetEntry = { data: LottieAnimationData; loops: boolean };

export type AsetProps = {
  id: string;
  style?: CSSProperties;
  /** Defaults to whether the asset was marked as looping in the library. */
  loop?: boolean;
  playbackRate?: number;
  /** Starts the animation this many frames in. */
  startFrom?: number;
};

/** Builds the <Aset id="..."/> component that scenes import from "./aset" for one render job. */
export function makeAset(library: Record<string, AsetEntry>) {
  return function Aset({ id, style, loop, playbackRate, startFrom }: AsetProps) {
    const entry = library[id];
    if (!entry) throw new Error(`Aset ${id} tidak ada di pekerjaan render ini.`);
    const animation = (
      <Lottie
        animationData={entry.data}
        loop={loop ?? entry.loops}
        playbackRate={playbackRate ?? 1}
        style={{ width: "100%", height: "100%", ...style }}
      />
    );
    if (!startFrom) return animation;
    return (
      <Sequence from={-Math.round(startFrom)} layout="none">
        {animation}
      </Sequence>
    );
  };
}
