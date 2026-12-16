# Gaya: Paper Cutout

Seperti potongan kertas berwarna yang ditumpuk di atas meja, gerakannya patah-patah ala stop-motion.

- Palet kertas hangat: latar kardus `#e8d5b0`, biru tua `#264653`, tosca `#2a9d8f`, oranye `#f4a261`, koral `#e76f51`, krem `#fefae0`, hijau daun `#8ab17d`.
- Setiap potongan adalah bentuk datar bersudut tidak sempurna (`<path>`), tanpa garis tepi.
- Lapisan: gambar dari belakang ke depan (bukit, tanah, benda, judul). Tiap potongan digambar dua kali: salinan hitam `opacity` 0.22 yang digeser `translate(4 5)`, lalu warna kertas di atasnya. Bayangan harus searah di seluruh adegan.
- Miringkan potongan sedikit (`rotate` sekitar -2 sampai 2 derajat) agar terasa digunting tangan.
- Teknik gerak patah: `const f = Math.floor(frame / 3) * 3` (sekitar 10 fps), lalu pakai `f` untuk semua `interpolate` dan `spring` sehingga potongan "melompat" antar pose.
- Potongan masuk bergantian dari tepi layar (geser dari bawah atau samping) dengan `spring` ringan, selang 3 frame.
- Benda yang berputar atau menggelinding ikut langkah `f`, bayangannya tidak ikut berputar.
- Hindari: gradien, garis tepi tipis, gerak yang sangat halus, bayangan lembut buram.
- Selesai sebelum frame terakhir dengan semua potongan diam di tempat.

Contoh lengkap yang lolos pemeriksaan ada di `paper-cutout.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
