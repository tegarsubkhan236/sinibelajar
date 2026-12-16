# Gaya: Stylized 3D

Mendekati tampilan 3D bergaya dengan SVG dan CSS saja: gradien mengilap, bayangan lembut, perspektif CSS. Bukan 3D sungguhan.

- Palet jenuh dan manis: latar gradien `#5b6cff` ke `#b06cff`, permukaan `#ffd98a` ke `#f0a24a`, sisi tebal `#7d4a1e`, benda utama `#ff4f78` dengan bayangan `#a1194a`, putih `#ffffff`.
- Tanpa garis tepi; volume dari `radialGradient` (pusat sekitar 0.3/0.28) ditambah sorot elips putih mengilap di kiri atas.
- Beri ketebalan: gambar sisi samping (poligon lebih gelap di bawah permukaan) agar benda terlihat seperti blok bervolume.
- Bayangan jatuh lembut: elips ungu tua `opacity` sekitar 0.45 dengan `feGaussianBlur` (`stdDeviation` sekitar 3.5); ikut posisi benda.
- Teks 3D: `textShadow` berlapis bergeser 2px per lapis dengan warna makin gelap, plus bayangan kabur di bawah; bungkus dengan `perspective` dan putar `rotateX`/`rotateY` dari `interpolate`/`spring`.
- Gerak: masuk dengan `spring` halus, benda membentur lalu memantul kecil (`damping` sekitar 6) dengan squash ringan.
- Skalakan ukuran CSS dengan `min(width, height) / 720`.
- Hindari: garis tepi hitam, warna datar tanpa kilau, gerak kaku, perspektif berlebihan sehingga teks sulit dibaca.
- Selesai dengan pose diam yang jelas sebelum frame terakhir.

Contoh lengkap yang lolos pemeriksaan ada di `stylized-3d.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
