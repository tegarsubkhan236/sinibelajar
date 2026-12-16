# Gaya: Realistic (semi-realistis)

Mendekati tampilan realistis dengan SVG dan CSS saja. Ini semi-realistis, bukan foto atau 3D sungguhan.

- Palet alami dan agak redup: langit `#6f9ccf` ke `#dfe7ee`, tanah `#7d8f5a` ke `#3f4b2c`, benda utama `#c8402f` dengan bayangan `#4a120d`, putih `#ffffff`.
- Tanpa garis tepi; bentuk dibangun dari `linearGradient` dan `radialGradient` berlapis. Sumber cahaya tunggal (misalnya kiri atas), titik sorot radial dengan `cx`/`cy` sekitar 0.35/0.3.
- Bayangan lembut: elips gelap berkeabuan dengan `opacity` sekitar 0.5 dan `<filter><feGaussianBlur stdDeviation="4" /></filter>` (filter SVG diizinkan validator); bayangan mengikuti posisi benda.
- Kedalaman: latar jauh (gunung, langit) diburamkan dengan `feGaussianBlur` yang lebih besar dan warna lebih pudar; benda dekat tajam.
- Gerak: ikuti fisika (percepatan `t * t`, putaran sesuai jarak); tanpa squash, tanpa pantulan berlebihan. Judul muncul dengan fade lembut dan bayangan tipis, huruf serif atau sans bersih.
- Hindari: garis tepi tebal, warna neon, bentuk datar tanpa bayangan, gerak yang melenting.
- Selesai dengan benda diam dan judul masih terbaca sebelum frame terakhir.

Contoh lengkap yang lolos pemeriksaan ada di `realistic.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
