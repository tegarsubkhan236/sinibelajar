# Gaya: Doodle Garis

Coretan pulpen tangan yang santai, garis bergoyang, warna sedikit meleset dari garis.

- Palet: kertas `#fffdf7`, pulpen `#222`, isi pastel `#bfe3d0`, kuning `#ffb703`, aksen merah `#e63946`. Garis selalu hitam, warna hanya sebagai isi atau penekanan.
- Garis tangan: jangan pakai `<line>` atau `<circle>` untuk garis tepi. Bangun `<path>` dari 8-20 titik yang digeser kecil dengan `random("kunci" + langkah)` (sekitar 3 px), `strokeLinecap="round"`, `strokeWidth` 2-3.
- Efek "boil": `langkah = Math.floor(frame / 5)` (sekitar 6 kali per detik) sehingga semua garis bergetar pelan dengan seed berbeda; benda tidak benar-benar diam.
- Warna meleset: isi digambar sebagai bentuk terpisah di bawah garis, digeser 3-6 px dan tanpa garis tepi, seperti cetakan yang tidak pas.
- Arsiran: tanah atau bayangan diberi garis-garis pendek miring, jarak sekitar 50 px; benda bulat boleh diberi spiral coretan yang berputar.
- Gerak: posisi benda dengan `interpolate`; kesan gerak lewat garis kecepatan bergelombang pendek merah di belakangnya, muncul bertahap.
- Teks bergaya tulisan tangan lewat string CSS (`'Segoe Print', 'Comic Sans MS', cursive`) dengan garis bawah bergoyang berwarna aksen.
- Hindari: garis lurus sempurna, gradien, bayangan halus, warna isi yang pas persis dengan garis, terlalu rapi.
- Semua coretan selesai sebelum frame terakhir; benda berhenti, goyangan garis boleh terus.

Contoh lengkap yang lolos pemeriksaan ada di `doodle-line.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
