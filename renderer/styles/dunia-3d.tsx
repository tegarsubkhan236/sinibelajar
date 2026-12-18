import React from "react";
import { interpolate, useCurrentFrame, useVideoConfig } from "remotion";
import { Adegan3D, Air, Garis3D, Gedung, Jalan, KotaLatar, LapisanTanah, Muncul, Pepohonan, Silinder, Tanah } from "./dunia3d";

// Contoh: menara baru berdiri di atas tiang pancang, lalu beban turun ke tanah keras.
export default function Scene() {
  const frame = useCurrentFrame();
  const { durationInFrames, width, height } = useVideoConfig();
  const akhir = durationInFrames - 1;
  const jauh = height > width ? 1.45 : 1;
  const beban = interpolate(frame, [akhir * 0.55, akhir * 0.85], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });

  return (
    <Adegan3D
      langit="senja"
      kamera={[
        { frame: 0, posisi: [210 * jauh, 150 * jauh, 260 * jauh], lihat: [0, 50, 0] },
        { frame: Math.round(akhir * 0.5), posisi: [140 * jauh, 70 * jauh, 190 * jauh], lihat: [0, 40, 0] },
        { frame: akhir, posisi: [110 * jauh, -25, 140 * jauh], lihat: [0, -30, 0] },
      ]}
      judul={{ kategori: "Rekayasa Fondasi", judul: "Berdiri di Atas Tiang", tanda: ["ILUSTRASI"] }}
      label={[
        { titik: [0, 120, 0], teks: "Menara baru", mulai: 20, selesai: Math.round(akhir * 0.5) },
        { titik: [-18, -30, 14], teks: "Tiang pancang", sub: "menembus tanah lunak", mulai: Math.round(akhir * 0.5) },
        { titik: [0, -62, 0], teks: "Lapisan tanah keras", mulai: Math.round(akhir * 0.7) },
      ]}
      angka={[{ nilai: "±60 m", keterangan: "kedalaman tiang", pojok: "kanan-atas", mulai: Math.round(akhir * 0.6) }]}
    >
      <Tanah />
      <Air posisi={[-260, 0.3, 0]} ukuran={[300, 900]} />
      <KotaLatar radiusDalam={320} radiusLuar={1000} jumlah={80} kosong={[150, 210]} />
      <Jalan dari={[90, -400]} ke={[90, 400]} lebar={16} mobil={12} />
      <Pepohonan pusat={[-60, 0, 70]} radius={40} jumlah={18} />
      <Muncul mulai={8} durasi={40} cara="tumbuh">
        <Gedung lebar={34} dalam={30} tinggi={120} benih="menara" />
      </Muncul>
      <LapisanTanah
        posisi={[0, -0.5, 0]}
        lebar={90}
        panjang={70}
        tembus={0.55}
        lapisan={[
          { tebal: 12, warna: "#c9a06a" },
          { tebal: 34, warna: "#7a5a3c" },
          { tebal: 22, warna: "#4f4a45" },
        ]}
      />
      {[-12, 0, 12].flatMap((x) =>
        [-10, 10].map((z) => (
          <Muncul key={`${x}${z}`} mulai={Math.round(akhir * 0.45)} durasi={30} cara="naik">
            <Silinder posisi={[x, -60, z]} jari={1.6} tinggi={60} warna="#b9b4aa" />
          </Muncul>
        )),
      )}
      <Garis3D titik={[[0, 120, 0], [0, 40, 0], [0, -20, 0], [0, -62, 0]]} kemajuan={beban} tebal={1.2} panah />
    </Adegan3D>
  );
}
