import React from "react";
import { interpolate, useCurrentFrame } from "remotion";
import { Adegan3D, Gedung, Tanah } from "./dunia3d";

export default function Scene() {
  const frame = useCurrentFrame();
  const tinggi = interpolate(frame, [0, 30], [10, 120], { extrapolateRight: "clamp" });
  return (
    <Adegan3D
      kamera={[
        { frame: 0, posisi: [160, 90, 160], lihat: [0, 30, 0] },
        { frame: 60, posisi: [120, 70, 180], lihat: [0, 40, 0] },
      ]}
      judul={{ kategori: "Uji", judul: "Gedung tumbuh" }}
      label={[{ titik: [0, tinggi, 0], teks: "Puncak" }]}
    >
      <Tanah />
      <Gedung posisi={[0, 0, 0]} tinggi={tinggi} />
    </Adegan3D>
  );
}
