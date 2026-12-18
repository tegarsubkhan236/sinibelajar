// The app's own 3D kit. Scenes import it as `import { Adegan3D, Gedung, ... } from "./dunia3d"`.
// Everything is drawn from code (boxes, cylinders, textures made from numbers), so there is no
// model or image file to load and no licence to track. Every movement comes from the frame number.
import { ThreeCanvas } from "@remotion/three";
import React, { createContext, useContext, useMemo } from "react";
import { AbsoluteFill, Easing, interpolate, random, spring, useCurrentFrame, useVideoConfig } from "remotion";
import * as THREE from "three";
import { useThree } from "@react-three/fiber";

export type Titik = [number, number, number];
export type KunciKamera = { frame: number; posisi: Titik; lihat: Titik; fov?: number };
export type Langit = "senja" | "siang" | "mendung" | "malam";
export type Kamera = { posisi: Titik; lihat: Titik; fov: number };

const DEKAT = 0.5;
const JAUH = 8000;
const KUNING = "#ffd21f";
const FONT = "'Segoe UI', 'Helvetica Neue', Arial, sans-serif";
const FONT_TEBAL = "'Segoe UI Black', 'Arial Black', 'Segoe UI', Arial, sans-serif";

type Suasana = {
  langit: [string, string, string]; // top, middle, horizon
  kabut: string;
  matahari: { warna: string; kuat: number; arah: Titik };
  langitCahaya: string;
  tanahCahaya: string;
  sekitar: number;
  malam: boolean;
};

const SUASANA: Record<Langit, Suasana> = {
  senja: {
    langit: ["#7d8fa8", "#d9b98f", "#f1d6ad"],
    kabut: "#e6cba3",
    matahari: { warna: "#ffd9a8", kuat: 2.6, arah: [-0.6, 0.45, 0.65] },
    langitCahaya: "#f7e2c2",
    tanahCahaya: "#4d5a3c",
    sekitar: 0.9,
    malam: false,
  },
  siang: {
    langit: ["#4f8fd0", "#9cc6e8", "#dbecf6"],
    kabut: "#d3e5f0",
    matahari: { warna: "#ffffff", kuat: 2.8, arah: [-0.4, 0.8, 0.45] },
    langitCahaya: "#e6f1fb",
    tanahCahaya: "#55623f",
    sekitar: 1.0,
    malam: false,
  },
  mendung: {
    langit: ["#6f7882", "#a4abb2", "#c6cacd"],
    kabut: "#bcc1c5",
    matahari: { warna: "#e9eef2", kuat: 1.2, arah: [-0.3, 0.9, 0.3] },
    langitCahaya: "#dfe4e8",
    tanahCahaya: "#4a5048",
    sekitar: 1.25,
    malam: false,
  },
  malam: {
    langit: ["#060b1c", "#15234a", "#33467a"],
    kabut: "#1b2a50",
    matahari: { warna: "#9db4ff", kuat: 0.7, arah: [0.4, 0.7, 0.5] },
    langitCahaya: "#4a5f9a",
    tanahCahaya: "#101418",
    sekitar: 0.55,
    malam: true,
  },
};

const SuasanaCtx = createContext<Suasana>(SUASANA.senja);

// ---------------------------------------------------------------- camera

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const lerpTitik = (a: Titik, b: Titik, t: number): Titik => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
const halus = Easing.inOut(Easing.cubic);

/** The camera at a frame: keys are sorted by frame and eased in and out between them. */
export function kameraPada(kunci: KunciKamera[], frame: number, fovBawaan: number): Kamera {
  const k = [...kunci].sort((a, b) => a.frame - b.frame);
  const ambil = (x: KunciKamera): Kamera => ({ posisi: x.posisi, lihat: x.lihat, fov: x.fov ?? fovBawaan });
  if (k.length === 0) return { posisi: [0, 60, 160], lihat: [0, 20, 0], fov: fovBawaan };
  if (frame <= k[0].frame) return ambil(k[0]);
  for (let i = 0; i < k.length - 1; i++) {
    const a = k[i];
    const b = k[i + 1];
    if (frame <= b.frame) {
      const t = halus(b.frame === a.frame ? 1 : (frame - a.frame) / (b.frame - a.frame));
      return {
        posisi: lerpTitik(a.posisi, b.posisi, t),
        lihat: lerpTitik(a.lihat, b.lihat, t),
        fov: lerp(a.fov ?? fovBawaan, b.fov ?? fovBawaan, t),
      };
    }
  }
  return ambil(k[k.length - 1]);
}

/** Where a 3D point lands on screen, 0..1 from the left and top; `terlihat` is false behind the camera. */
export function proyeksikan(kamera: Kamera, aspek: number, titik: Titik) {
  const cam = new THREE.PerspectiveCamera(kamera.fov, aspek, DEKAT, JAUH);
  cam.position.set(...kamera.posisi);
  cam.lookAt(...kamera.lihat);
  cam.updateMatrixWorld();
  const v = new THREE.Vector3(...titik).project(cam);
  return { x: (v.x + 1) / 2, y: (1 - v.y) / 2, terlihat: v.z > -1 && v.z < 1 };
}

/** Sets R3F's own camera for this frame, so the 3D view and the 2D labels use the same camera. */
const AturKamera: React.FC<{ kamera: Kamera }> = ({ kamera }) => {
  const camera = useThree((s) => s.camera) as THREE.PerspectiveCamera;
  const size = useThree((s) => s.size);
  camera.near = DEKAT;
  camera.far = JAUH;
  camera.fov = kamera.fov;
  camera.aspect = size.width / Math.max(size.height, 1);
  camera.position.set(...kamera.posisi);
  camera.lookAt(...kamera.lihat);
  camera.updateProjectionMatrix();
  camera.updateMatrixWorld();
  return null;
};

// ---------------------------------------------------------------- overlays

export type Judul = {
  kategori?: string;
  judul: string;
  /** Short tags such as "ILUSTRASI", "DIPERCEPAT", "SKALA DIPERBESAR". */
  tanda?: string[];
  /** Only a source the narration itself names. Never made up. */
  sumber?: string;
};

export type Label = {
  titik: Titik;
  teks: string;
  sub?: string;
  mulai?: number;
  selesai?: number;
  sisi?: "kiri" | "kanan";
};

export type Angka = {
  nilai: string;
  keterangan: string;
  /** Anchored to a 3D point, or to a screen corner when left out. */
  titik?: Titik;
  pojok?: "kiri-atas" | "kanan-atas" | "kiri-bawah" | "kanan-bawah";
  mulai?: number;
  selesai?: number;
};

function useMuncul(mulai = 0, selesai?: number) {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const masuk = spring({ frame: frame - mulai, fps, config: { damping: 200 }, durationInFrames: 12 });
  const akhir = selesai ?? durationInFrames;
  const keluar = interpolate(frame, [akhir - 8, akhir], [1, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  return Math.min(masuk, keluar);
}

const JudulAdegan: React.FC<{ judul: Judul; u: number; tegak: boolean }> = ({ judul, u, tegak }) => {
  const tampil = useMuncul(0);
  return (
    <div
      style={{
        position: "absolute",
        left: 30 * u,
        right: 30 * u,
        top: (tegak ? 150 : 34) * u,
        opacity: tampil,
        transform: `translateY(${(1 - tampil) * -10 * u}px)`,
        fontFamily: FONT,
        textShadow: `0 ${2 * u}px ${6 * u}px rgba(0,0,0,0.55)`,
      }}
    >
      {judul.kategori ? (
        <div style={{ color: KUNING, fontSize: 14 * u, fontWeight: 800, letterSpacing: 2.2 * u, textTransform: "uppercase" }}>
          {judul.kategori}
        </div>
      ) : null}
      <div style={{ color: "#ffffff", fontSize: 36 * u, fontWeight: 800, lineHeight: 1.12, marginTop: 4 * u }}>{judul.judul}</div>
      <div style={{ display: "flex", flexWrap: "wrap", gap: 6 * u, marginTop: 8 * u, textShadow: "none" }}>
        {(judul.tanda ?? []).map((t) => (
          <span
            key={t}
            style={{ background: KUNING, color: "#111", fontSize: 11 * u, fontWeight: 800, padding: `${2 * u}px ${6 * u}px`, letterSpacing: 0.8 * u, textTransform: "uppercase" }}
          >
            {t}
          </span>
        ))}
        {judul.sumber ? (
          <span style={{ background: "rgba(20,22,26,0.78)", color: "#e9e9e9", fontSize: 11 * u, fontWeight: 600, padding: `${2 * u}px ${6 * u}px` }}>
            Sumber: {judul.sumber}
          </span>
        ) : null}
      </div>
    </div>
  );
};

const PenandaLabel: React.FC<{ label: Label; kamera: Kamera; u: number }> = ({ label, kamera, u }) => {
  const { width, height } = useVideoConfig();
  const tampil = useMuncul(label.mulai ?? 0, label.selesai);
  const p = proyeksikan(kamera, width / height, label.titik);
  if (!p.terlihat || tampil <= 0.001) return null;
  const x = p.x * width;
  const y = p.y * height;
  const kiri = label.sisi ? label.sisi === "kiri" : p.x > 0.55;
  const jarakX = 26 * u;
  const jarakY = 54 * u;
  const lebarMaks = Math.min(260 * u, width * 0.42);
  const kotakX = kiri ? Math.max(12 * u, x - jarakX - lebarMaks) : Math.min(width - lebarMaks - 12 * u, x + jarakX);
  const kotakY = Math.max(12 * u, y - jarakY);
  const ujungX = kiri ? x - jarakX : x + jarakX;
  return (
    <div style={{ position: "absolute", inset: 0, opacity: tampil }}>
      <svg width={width} height={height} style={{ position: "absolute", inset: 0 }}>
        <polyline points={`${x},${y} ${ujungX},${kotakY + 14 * u}`} fill="none" stroke={KUNING} strokeWidth={2 * u} />
        <rect x={x - 5 * u} y={y - 5 * u} width={10 * u} height={10 * u} fill={KUNING} stroke="#111" strokeWidth={1.2 * u} transform={`rotate(45 ${x} ${y})`} />
      </svg>
      <div
        style={{
          position: "absolute",
          left: kotakX,
          top: kotakY,
          width: lebarMaks,
          display: "flex",
          justifyContent: kiri ? "flex-end" : "flex-start",
          transform: `scale(${0.9 + 0.1 * tampil})`,
          transformOrigin: kiri ? "right top" : "left top",
        }}
      >
        <div style={{ background: "rgba(18,20,24,0.86)", borderLeft: `${3 * u}px solid ${KUNING}`, padding: `${5 * u}px ${9 * u}px`, fontFamily: FONT }}>
          <div style={{ color: "#fff", fontSize: 17 * u, fontWeight: 700, lineHeight: 1.2 }}>{label.teks}</div>
          {label.sub ? <div style={{ color: "#cfcfcf", fontSize: 12 * u, marginTop: 2 * u }}>{label.sub}</div> : null}
        </div>
      </div>
    </div>
  );
};

const KartuAngka: React.FC<{ angka: Angka; kamera: Kamera; u: number; tegak: boolean }> = ({ angka, kamera, u, tegak }) => {
  const { width, height } = useVideoConfig();
  const tampil = useMuncul(angka.mulai ?? 0, angka.selesai);
  if (tampil <= 0.001) return null;
  let left: number;
  let top: number;
  if (angka.titik) {
    const p = proyeksikan(kamera, width / height, angka.titik);
    if (!p.terlihat) return null;
    left = Math.min(Math.max(p.x * width - 70 * u, 12 * u), width - 180 * u);
    top = Math.min(Math.max(p.y * height - 70 * u, 12 * u), height - 90 * u);
  } else {
    const pojok = angka.pojok ?? "kanan-atas";
    const atas = (tegak ? 290 : 150) * u;
    const bawah = height - (tegak ? 470 : 250) * u;
    left = pojok.startsWith("kiri") ? 30 * u : width - 220 * u;
    top = pojok.endsWith("atas") ? atas : bawah;
  }
  return (
    <div
      style={{
        position: "absolute",
        left,
        top,
        opacity: tampil,
        transform: `translateY(${(1 - tampil) * 12 * u}px)`,
        background: "rgba(18,20,24,0.86)",
        borderLeft: `${4 * u}px solid ${KUNING}`,
        padding: `${6 * u}px ${12 * u}px`,
        fontFamily: FONT,
      }}
    >
      <div style={{ color: KUNING, fontSize: 32 * u, fontWeight: 900, lineHeight: 1.05, fontFamily: FONT_TEBAL }}>{angka.nilai}</div>
      <div style={{ color: "#fff", fontSize: 11 * u, fontWeight: 700, letterSpacing: 1.2 * u, textTransform: "uppercase", marginTop: 3 * u }}>
        {angka.keterangan}
      </div>
    </div>
  );
};

// ---------------------------------------------------------------- the scene

export type Adegan3DProps = {
  kamera: KunciKamera[];
  langit?: Langit;
  /** Fog distance: where things fade into the horizon colour. */
  kabut?: [number, number];
  judul?: Judul;
  label?: Label[];
  angka?: Angka[];
  /** 2D content on top of the 3D view, such as <Aktor />. */
  lapisan?: React.ReactNode;
  children?: React.ReactNode;
};

/**
 * The whole 3D scene: sky, light, fog and camera, then the 3D children, then the 2D overlays
 * (title, pointer labels, number cards). The app adds the word-by-word captions itself.
 */
export const Adegan3D: React.FC<Adegan3DProps> = ({ kamera, langit = "senja", kabut, judul, label, angka, lapisan, children }) => {
  const frame = useCurrentFrame();
  const { width, height } = useVideoConfig();
  const u = Math.min(width, height) / 720;
  const tegak = height > width;
  const suasana = SUASANA[langit] ?? SUASANA.senja;
  const kam = kameraPada(kamera, frame, tegak ? 62 : 45);
  const [kabutDekat, kabutJauh] = kabut ?? [250, 1600];
  const [atas, tengah, cakrawala] = suasana.langit;
  const m = suasana.matahari.arah;
  return (
    <AbsoluteFill style={{ background: `linear-gradient(180deg, ${atas} 0%, ${tengah} 48%, ${cakrawala} 70%, ${cakrawala} 100%)` }}>
      <ThreeCanvas width={width} height={height} shadows gl={{ antialias: true, alpha: true, preserveDrawingBuffer: true }}>
        <SuasanaCtx.Provider value={suasana}>
          <AturKamera kamera={kam} />
          <fog attach="fog" args={[suasana.kabut, kabutDekat, kabutJauh]} />
          <hemisphereLight args={[suasana.langitCahaya, suasana.tanahCahaya, suasana.sekitar]} />
          <directionalLight
            position={[m[0] * 600, m[1] * 600, m[2] * 600]}
            color={suasana.matahari.warna}
            intensity={suasana.matahari.kuat}
            castShadow
            shadow-mapSize-width={2048}
            shadow-mapSize-height={2048}
            shadow-camera-left={-500}
            shadow-camera-right={500}
            shadow-camera-top={500}
            shadow-camera-bottom={-500}
            shadow-camera-near={10}
            shadow-camera-far={1800}
            shadow-bias={-0.0004}
          />
          {children}
        </SuasanaCtx.Provider>
      </ThreeCanvas>
      {lapisan ? <AbsoluteFill>{lapisan}</AbsoluteFill> : null}
      <AbsoluteFill style={{ background: "linear-gradient(180deg, rgba(0,0,0,0.42) 0%, rgba(0,0,0,0) 26%)" }} />
      {(label ?? []).map((l, i) => (
        <PenandaLabel key={i} label={l} kamera={kam} u={u} />
      ))}
      {(angka ?? []).map((a, i) => (
        <KartuAngka key={i} angka={a} kamera={kam} u={u} tegak={tegak} />
      ))}
      {judul ? <JudulAdegan judul={judul} u={u} tegak={tegak} /> : null}
    </AbsoluteFill>
  );
};

// ---------------------------------------------------------------- textures from numbers

const teksturCache = new Map<string, THREE.DataTexture>();

function buatTekstur(kunci: string, lebar: number, tinggi: number, isi: (x: number, y: number) => [number, number, number]) {
  const ada = teksturCache.get(kunci);
  if (ada) return ada;
  const data = new Uint8Array(lebar * tinggi * 4);
  for (let y = 0; y < tinggi; y++) {
    for (let x = 0; x < lebar; x++) {
      const [r, g, b] = isi(x, y);
      const i = (y * lebar + x) * 4;
      data[i] = r;
      data[i + 1] = g;
      data[i + 2] = b;
      data[i + 3] = 255;
    }
  }
  const t = new THREE.DataTexture(data, lebar, tinggi, THREE.RGBAFormat);
  t.colorSpace = THREE.SRGBColorSpace;
  t.wrapS = THREE.RepeatWrapping;
  t.wrapT = THREE.RepeatWrapping;
  t.magFilter = THREE.LinearFilter;
  t.minFilter = THREE.LinearMipmapLinearFilter;
  t.generateMipmaps = true;
  t.anisotropy = 8;
  t.needsUpdate = true;
  teksturCache.set(kunci, t);
  return t;
}

const hex = (warna: string): [number, number, number] => {
  const c = new THREE.Color(warna);
  return [Math.round(c.r * 255), Math.round(c.g * 255), Math.round(c.b * 255)];
};
const geser = ([r, g, b]: [number, number, number], d: number): [number, number, number] => [
  Math.max(0, Math.min(255, r + d)),
  Math.max(0, Math.min(255, g + d)),
  Math.max(0, Math.min(255, b + d)),
];

/** A facade tile: 8 columns x 8 floors of windows between wall strips. */
function teksturFasad(dinding: string, kaca: string, nyala: boolean, benih: string) {
  const W = 64;
  const H = 64;
  const d = hex(dinding);
  const k = hex(kaca);
  return buatTekstur(`fasad|${dinding}|${kaca}|${nyala}|${benih}`, W, H, (x, y) => {
    const kol = Math.floor(x / 8);
    const lan = Math.floor(y / 8);
    const diJendela = x % 8 >= 1 && x % 8 <= 6 && y % 8 >= 2;
    if (!diJendela) return nyala ? [0, 0, 0] : geser(d, (y % 8 === 0 ? -14 : 0));
    const r = random(`${benih}-${kol}-${lan}`);
    if (nyala) return r > 0.55 ? geser([255, 214, 140], Math.round(r * 30) - 15) : [0, 0, 0];
    return geser(k, Math.round((r - 0.5) * 40) + (y % 8 === 2 ? 22 : 0));
  });
}

function teksturRumput(warna: string) {
  const w = hex(warna);
  return buatTekstur(`rumput|${warna}`, 128, 128, (x, y) => {
    const kasar = random(`r-${Math.floor(x / 6)}-${Math.floor(y / 6)}`);
    const halusNoise = random(`h-${x}-${y}`);
    return geser(w, Math.round((kasar - 0.5) * 34 + (halusNoise - 0.5) * 14));
  });
}

// ---------------------------------------------------------------- building blocks

type Dasar = { posisi?: Titik; rotasi?: Titik };

export type BahanProps = { warna?: string; kasar?: number; logam?: number; tembus?: number };

const Bahan: React.FC<BahanProps> = ({ warna = "#d9d4c8", kasar = 0.75, logam = 0.05, tembus }) => (
  <meshStandardMaterial color={warna} roughness={kasar} metalness={logam} transparent={tembus !== undefined} opacity={tembus ?? 1} />
);

/** A box standing on its base: `posisi` is the middle of the bottom face. */
export const Kotak: React.FC<Dasar & BahanProps & { ukuran: Titik }> = ({ posisi = [0, 0, 0], rotasi = [0, 0, 0], ukuran, ...bahan }) => (
  <mesh position={[posisi[0], posisi[1] + ukuran[1] / 2, posisi[2]]} rotation={rotasi} castShadow receiveShadow>
    <boxGeometry args={ukuran} />
    <Bahan {...bahan} />
  </mesh>
);

/** A cylinder standing on its base (piles, tanks, columns). */
export const Silinder: React.FC<Dasar & BahanProps & { jari: number; tinggi: number; jariAtas?: number; sisi?: number }> = ({
  posisi = [0, 0, 0],
  rotasi = [0, 0, 0],
  jari,
  tinggi,
  jariAtas,
  sisi = 32,
  ...bahan
}) => (
  <mesh position={[posisi[0], posisi[1] + tinggi / 2, posisi[2]]} rotation={rotasi} castShadow receiveShadow>
    <cylinderGeometry args={[jariAtas ?? jari, jari, tinggi, sisi]} />
    <Bahan {...bahan} />
  </mesh>
);

export const Bola: React.FC<Dasar & BahanProps & { jari: number }> = ({ posisi = [0, 0, 0], jari, ...bahan }) => (
  <mesh position={posisi} castShadow receiveShadow>
    <sphereGeometry args={[jari, 32, 24]} />
    <Bahan {...bahan} />
  </mesh>
);

/** Ground with a grass texture. `ukuran` is the side length. */
export const Tanah: React.FC<{ ukuran?: number; warna?: string; tinggi?: number }> = ({ ukuran = 4000, warna = "#5f7a3e", tinggi = 0 }) => {
  const peta = useMemo(() => {
    const t = teksturRumput(warna).clone();
    t.repeat.set(ukuran / 60, ukuran / 60);
    t.needsUpdate = true;
    return t;
  }, [warna, ukuran]);
  return (
    <mesh rotation={[-Math.PI / 2, 0, 0]} position={[0, tinggi, 0]} receiveShadow>
      <planeGeometry args={[ukuran, ukuran]} />
      <meshStandardMaterial map={peta} roughness={0.95} metalness={0} />
    </mesh>
  );
};

/** Water: a flat glossy surface with slow ripples of light. */
export const Air: React.FC<{ posisi?: Titik; ukuran?: [number, number]; warna?: string }> = ({ posisi = [0, 0.2, 0], ukuran = [800, 800], warna = "#41646f" }) => {
  const frame = useCurrentFrame();
  const kilau = 0.28 + 0.04 * Math.sin(frame / 25);
  return (
    <mesh rotation={[-Math.PI / 2, 0, 0]} position={posisi} receiveShadow>
      <planeGeometry args={ukuran} />
      <meshStandardMaterial color={warna} roughness={kilau} metalness={0.35} />
    </mesh>
  );
};

/** A tower with window rows. `posisi` is the middle of its foot. */
export const Gedung: React.FC<
  Dasar & { lebar?: number; dalam?: number; tinggi: number; dinding?: string; kaca?: string; tinggiLantai?: number; benih?: string }
> = ({ posisi = [0, 0, 0], rotasi = [0, 0, 0], lebar = 30, dalam = 30, tinggi, dinding = "#e8e1d2", kaca = "#6f8796", tinggiLantai = 3.6, benih = "g" }) => {
  const { malam } = useContext(SuasanaCtx);
  const [depan, samping, nyalaDepan, nyalaSamping] = useMemo(() => {
    const ulang = (t: THREE.DataTexture, l: number) => {
      const c = t.clone();
      c.repeat.set(l / 24, tinggi / (tinggiLantai * 8));
      c.needsUpdate = true;
      return c;
    };
    const dasar = teksturFasad(dinding, kaca, false, benih);
    const nyala = teksturFasad(dinding, kaca, true, benih);
    return [ulang(dasar, lebar), ulang(dasar, dalam), ulang(nyala, lebar), ulang(nyala, dalam)];
  }, [dinding, kaca, benih, lebar, dalam, tinggi, tinggiLantai]);
  const sisi = (peta: THREE.Texture, nyala: THREE.Texture) => (
    <meshStandardMaterial
      map={peta}
      roughness={0.45}
      metalness={0.25}
      emissive={malam ? "#ffffff" : "#000000"}
      emissiveMap={malam ? nyala : null}
      emissiveIntensity={malam ? 0.9 : 0}
    />
  );
  const atap = <meshStandardMaterial color={dinding} roughness={0.8} />;
  return (
    <group position={posisi} rotation={rotasi}>
      <mesh position={[0, tinggi / 2, 0]} castShadow receiveShadow>
        <boxGeometry args={[lebar, tinggi, dalam]} />
        {sisi(samping, nyalaSamping)}
        {sisi(samping, nyalaSamping)}
        {atap}
        {atap}
        {sisi(depan, nyalaDepan)}
        {sisi(depan, nyalaDepan)}
      </mesh>
    </group>
  );
};

/** A ring of background towers placed from a seed, so the skyline never changes between frames. */
export const KotaLatar: React.FC<{
  pusat?: Titik;
  radiusDalam?: number;
  radiusLuar?: number;
  jumlah?: number;
  tinggiMin?: number;
  tinggiMaks?: number;
  benih?: string;
  /** Leave this sector free (degrees, 0 = +x axis, counter-clockwise), e.g. for a bay. */
  kosong?: [number, number];
}> = ({ pusat = [0, 0, 0], radiusDalam = 260, radiusLuar = 900, jumlah = 70, tinggiMin = 40, tinggiMaks = 220, benih = "kota", kosong }) => {
  const daftar = useMemo(() => {
    const hasil: { p: Titik; l: number; d: number; t: number; dinding: string; kaca: string; s: string }[] = [];
    const palet = [
      ["#d8d2c4", "#5f7684"],
      ["#b9b5ad", "#4d5f6b"],
      ["#e2dccd", "#7a8f9a"],
      ["#9fa7ad", "#3f525e"],
      ["#c9bfa9", "#6b7d73"],
    ];
    for (let i = 0; i < jumlah; i++) {
      const s = `${benih}-${i}`;
      const sudut = random(`${s}-a`) * 360;
      if (kosong && sudut >= kosong[0] && sudut <= kosong[1]) continue;
      const r = radiusDalam + random(`${s}-r`) * (radiusLuar - radiusDalam);
      const rad = (sudut * Math.PI) / 180;
      const t = tinggiMin + Math.pow(random(`${s}-t`), 1.6) * (tinggiMaks - tinggiMin);
      const [dinding, kaca] = palet[Math.floor(random(`${s}-c`) * palet.length)];
      hasil.push({
        p: [pusat[0] + Math.cos(rad) * r, pusat[1], pusat[2] - Math.sin(rad) * r],
        l: 18 + random(`${s}-l`) * 26,
        d: 18 + random(`${s}-d`) * 26,
        t,
        dinding,
        kaca,
        s,
      });
    }
    return hasil;
  }, [pusat, radiusDalam, radiusLuar, jumlah, tinggiMin, tinggiMaks, benih, kosong]);
  return (
    <group>
      {daftar.map((g) => (
        <Gedung key={g.s} posisi={g.p} lebar={g.l} dalam={g.d} tinggi={g.t} dinding={g.dinding} kaca={g.kaca} benih={g.s} />
      ))}
    </group>
  );
};

/** A tree: trunk and two or three leafy blobs. */
export const Pohon: React.FC<{ posisi?: Titik; tinggi?: number; warna?: string; benih?: string }> = ({ posisi = [0, 0, 0], tinggi = 8, warna = "#3f6b2f", benih = "p" }) => {
  const daun = [0, 1, 2].map((i) => ({
    x: (random(`${benih}-x${i}`) - 0.5) * tinggi * 0.3,
    z: (random(`${benih}-z${i}`) - 0.5) * tinggi * 0.3,
    y: tinggi * (0.6 + i * 0.13),
    r: tinggi * (0.32 - i * 0.05),
  }));
  return (
    <group position={posisi}>
      <mesh position={[0, tinggi * 0.3, 0]} castShadow>
        <cylinderGeometry args={[tinggi * 0.04, tinggi * 0.06, tinggi * 0.6, 8]} />
        <meshStandardMaterial color="#5a4632" roughness={0.9} />
      </mesh>
      {daun.map((d, i) => (
        <mesh key={i} position={[d.x, d.y, d.z]} castShadow receiveShadow>
          <icosahedronGeometry args={[d.r, 1]} />
          <meshStandardMaterial color={warna} roughness={0.9} flatShading />
        </mesh>
      ))}
    </group>
  );
};

/** Trees scattered inside a circle from a seed. */
export const Pepohonan: React.FC<{ pusat?: Titik; radius?: number; jumlah?: number; tinggi?: number; benih?: string }> = ({
  pusat = [0, 0, 0],
  radius = 60,
  jumlah = 30,
  tinggi = 9,
  benih = "hutan",
}) => (
  <group>
    {Array.from({ length: jumlah }, (_, i) => {
      const a = random(`${benih}-a${i}`) * Math.PI * 2;
      const r = Math.sqrt(random(`${benih}-r${i}`)) * radius;
      const t = tinggi * (0.7 + random(`${benih}-t${i}`) * 0.6);
      return <Pohon key={i} posisi={[pusat[0] + Math.cos(a) * r, pusat[1], pusat[2] + Math.sin(a) * r]} tinggi={t} benih={`${benih}-${i}`} />;
    })}
  </group>
);

/** A straight road from `dari` to `ke` (x, z) with lane marks and cars that drive with the frame. */
export const Jalan: React.FC<{ dari: [number, number]; ke: [number, number]; lebar?: number; mobil?: number; tinggi?: number }> = ({
  dari,
  ke,
  lebar = 14,
  mobil = 10,
  tinggi = 0.15,
}) => {
  const frame = useCurrentFrame();
  const dx = ke[0] - dari[0];
  const dz = ke[1] - dari[1];
  const panjang = Math.hypot(dx, dz);
  const sudut = Math.atan2(-dz, dx);
  const tengah: Titik = [(dari[0] + ke[0]) / 2, tinggi, (dari[1] + ke[1]) / 2];
  const warnaMobil = ["#f4f4f4", "#c0392b", "#2c3e50", "#d4ac0d", "#7f8c8d", "#1f618d"];
  return (
    <group position={tengah} rotation={[0, sudut, 0]}>
      <mesh rotation={[-Math.PI / 2, 0, 0]} receiveShadow>
        <planeGeometry args={[panjang, lebar]} />
        <meshStandardMaterial color="#3a3d40" roughness={0.9} />
      </mesh>
      {Array.from({ length: Math.floor(panjang / 12) }, (_, i) => (
        <mesh key={i} rotation={[-Math.PI / 2, 0, 0]} position={[-panjang / 2 + 6 + i * 12, 0.05, 0]}>
          <planeGeometry args={[5, 0.4]} />
          <meshStandardMaterial color="#e8e2c8" roughness={0.8} />
        </mesh>
      ))}
      {Array.from({ length: mobil }, (_, i) => {
        const arah = i % 2 === 0 ? 1 : -1;
        const laju = 0.35 + random(`mobil-v${i}`) * 0.3;
        const awal = random(`mobil-s${i}`) * panjang;
        const x = ((((awal + frame * laju * arah) % panjang) + panjang) % panjang) - panjang / 2;
        return (
          <mesh key={i} position={[x, 0.9, (arah * lebar) / 4]} castShadow>
            <boxGeometry args={[4.2, 1.6, 2]} />
            <meshStandardMaterial color={warnaMobil[i % warnaMobil.length]} roughness={0.4} metalness={0.4} />
          </mesh>
        );
      })}
    </group>
  );
};

/** A cut-away block of soil layers going down from `posisi` (the middle of its top face). */
/** `tembus` (0..1) makes the soil see-through, so piles and foundations inside it show. */
export const LapisanTanah: React.FC<{
  posisi?: Titik;
  lebar?: number;
  panjang?: number;
  lapisan: { tebal: number; warna: string }[];
  tembus?: number;
}> = ({ posisi = [0, 0, 0], lebar = 80, panjang = 80, lapisan, tembus }) => {
  let turun = 0;
  return (
    <group position={posisi}>
      {lapisan.map((l, i) => {
        const y = -turun - l.tebal / 2;
        turun += l.tebal;
        return (
          <mesh key={i} position={[0, y, 0]} receiveShadow castShadow>
            <boxGeometry args={[lebar, l.tebal, panjang]} />
            <meshStandardMaterial color={l.warna} roughness={0.95} transparent={tembus !== undefined} opacity={tembus ?? 1} depthWrite={tembus === undefined} />
          </mesh>
        );
      })}
    </group>
  );
};

/** Makes its children appear at `mulai`: rising from the ground, growing upward, or scaling in. */
export const Muncul: React.FC<{ mulai?: number; durasi?: number; cara?: "naik" | "tumbuh" | "skala"; posisi?: Titik; children?: React.ReactNode }> = ({
  mulai = 0,
  durasi = 24,
  cara = "tumbuh",
  posisi = [0, 0, 0],
  children,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const t = spring({ frame: frame - mulai, fps, config: { damping: 200 }, durationInFrames: durasi });
  const k = Math.max(t, 0.0001);
  const skala: Titik = cara === "tumbuh" ? [1, k, 1] : cara === "skala" ? [k, k, k] : [1, 1, 1];
  const naik = cara === "naik" ? (1 - t) * -60 : 0;
  return (
    <group position={[posisi[0], posisi[1] + naik, posisi[2]]} scale={skala} visible={t > 0.001}>
      {children}
    </group>
  );
};

/** A thick line through points (forces, load paths, routes). `kemajuan` 0..1 draws it bit by bit. */
export const Garis3D: React.FC<{ titik: Titik[]; warna?: string; tebal?: number; kemajuan?: number; panah?: boolean; menyala?: boolean }> = ({
  titik,
  warna = KUNING,
  tebal = 1,
  kemajuan = 1,
  panah = false,
  menyala = true,
}) => {
  const kurva = useMemo(() => new THREE.CatmullRomCurve3(titik.map((t) => new THREE.Vector3(...t))), [titik]);
  const p = Math.min(Math.max(kemajuan, 0), 1);
  const geo = useMemo(() => {
    if (p <= 0.001) return null;
    const pts = kurva.getSpacedPoints(80).slice(0, Math.max(2, Math.ceil(81 * p)));
    return new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), 64, tebal, 8, false);
  }, [kurva, p, tebal]);
  if (!geo) return null;
  const ujung = kurva.getPointAt(p);
  const arah = kurva.getTangentAt(p);
  const putar = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), arah.normalize());
  const bahan = <meshStandardMaterial color={warna} emissive={menyala ? warna : "#000000"} emissiveIntensity={menyala ? 0.6 : 0} roughness={0.5} />;
  return (
    <group>
      <mesh geometry={geo}>{bahan}</mesh>
      {panah ? (
        <mesh position={ujung} quaternion={putar}>
          <coneGeometry args={[tebal * 3, tebal * 7, 16]} />
          {bahan}
        </mesh>
      ) : null}
    </group>
  );
};
