import React from "react";
import { Aktor } from "./aktor";
import { Adegan3D, Tanah } from "./dunia3d";

export default function Scene() {
  return (
    <Adegan3D
      kamera={[{ frame: 0, posisi: [0, 20, 80], lihat: [0, 10, 0] }]}
      lapisan={
        <Aktor id="raka" ekspresi="senang" style={{ position: "absolute", left: 100, top: 100, width: 300, height: 600 }} />
      }
    >
      <Tanah />
    </Adegan3D>
  );
}
