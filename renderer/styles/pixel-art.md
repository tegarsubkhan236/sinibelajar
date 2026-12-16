# Gaya: Pixel Art

Gaya game retro: semua tersusun dari kotak piksel besar dengan palet kecil.

- Palet kecil ala 16 warna: langit `#5fcde4`, rumput `#6abe30`, tanah `#8a5a2b`, merah `#d95763`, kuning `#fbf236`, tinta `#222034`, putih `#ffffff`.
- Teknik: kanvas SVG `viewBox="0 0 640 360"` dengan `shapeRendering="crispEdges"`; satu piksel = `<rect>` berukuran tetap (misalnya 8 x 8). Semua posisi dibulatkan ke kelipatan itu: `Math.round(v / 8) * 8`.
- Sprite disimpan sebagai larik string (`"..XX.."`), digambar dengan `map` menjadi `rect`; tidak ada lingkaran, garis miring halus, atau gradien. Tanah miring dibuat dari kolom bertangga.
- Tanpa `stroke` dan tanpa anti-aliasing; bayangan teks dengan menggambar teks yang sama bergeser 3 px.
- Gerak bertangga: `const f = Math.floor(frame / 3) * 3` (sekitar 10 fps) lalu pakai `f` untuk semua posisi; benda berputar lewat bingkai sprite (misalnya satu piksel terang yang berpindah di tepi), bukan `rotate`.
- Teks muncul seperti mesin ketik: `"...".slice(0, jumlahHuruf)` dengan jumlah naik per beberapa frame; font hanya string CSS monospace.
- Hindari: `rotate` atau skala halus pada sprite, warna di luar palet, blur, ukuran piksel yang berbeda-beda dalam satu adegan.
- Selesai sebelum frame terakhir, sprite berhenti di kotak grid.

Contoh lengkap yang lolos pemeriksaan ada di `pixel-art.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
