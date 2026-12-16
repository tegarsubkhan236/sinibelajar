import React from "react";
import { AbsoluteFill } from "remotion";
import { Aset } from "./aset";

export default function Scene() {
  return (
    <AbsoluteFill style={{ background: "#fff8e7", alignItems: "center", justifyContent: "center" }}>
      <div style={{ width: 400, height: 400 }}>
        <Aset id="a1b2c3d4e5f6" />
      </div>
    </AbsoluteFill>
  );
}
