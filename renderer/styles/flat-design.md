# Gaya: Flat Design

Bentuk geometris sederhana dengan warna solid, bersih dan modern.

- Palet terbatas, 4-5 warna: latar krem `#f4f1ea`, biru tua `#264653`, hijau tosca `#06d6a0`, koral `#ff6b6b`, kuning `#ffd166`.
- Teknik: `<circle>`, `<rect>`, `<polygon>` dengan `fill` solid. Tanpa `stroke` (garis tepi), tanpa gradien, tanpa bayangan, tanpa tekstur.
- Objek disusun dari bentuk dasar (lingkaran, persegi, segitiga); detail kecil cukup satu bentuk tambahan berwarna lain.
- Komposisi rata dan sejajar grid, banyak ruang kosong, kontras warna tinggi antara teks dan latar.
- Teks tebal tanpa efek (judul sekitar 40 px, kali `min(width, height) / 720`), `fontFamily` hanya string CSS seperti `Bahnschrift, 'Segoe UI', sans-serif`.
- Gerak: `spring` dengan `damping` sekitar 14 agar bentuk "muncul" (skala atau geser pendek), lalu bergerak mulus dengan `interpolate`.
- Percepatan wajar: jarak sebanding kuadrat waktu, bukan kecepatan konstan, untuk benda jatuh atau menggelinding.
- Munculkan elemen satu per satu dengan jeda 4-6 frame; jangan semuanya sekaligus.
- Hindari: garis tepi tebal, gradien, bayangan lembut, detail realistis, lebih dari 5 warna.
- Selesai sebelum frame terakhir (sekitar 8 frame cadangan), lalu diam.

Contoh lengkap yang lolos pemeriksaan ada di `flat-design.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
