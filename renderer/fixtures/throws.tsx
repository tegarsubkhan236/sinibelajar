import React from "react";
import { Adegan3D } from "./dunia3d";

export default function Scene() {
  throw new Error("kotak rusak");
  return <Adegan3D kamera={[{ frame: 0, posisi: [0, 10, 10], lihat: [0, 0, 0] }]} />;
}
