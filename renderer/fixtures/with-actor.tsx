import React from "react";
import { AbsoluteFill } from "remotion";
import { Aktor } from "./aktor";

export default function Scene() {
  return (
    <AbsoluteFill style={{ background: "#fffbe8" }}>
      <Aktor id="raka" ekspresi="senang" style={{ position: "absolute", left: 100, top: 100, width: 300, height: 600 }} />
    </AbsoluteFill>
  );
}
