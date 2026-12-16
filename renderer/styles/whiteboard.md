# Gaya: Whiteboard

Penjelasan seperti spidol yang digambar langsung di papan tulis putih.

- Latar putih `#fafafa` dengan bingkai papan abu-abu `#c9ced3`; spidol hitam `#222`, biru `#2b6fd6`, merah `#d63b3b` (hanya 3 warna spidol).
- Hanya garis, tanpa isi warna: `fill="none"`, `strokeLinecap="round"`, `strokeWidth` sekitar 4 (kali `min(width, height) / 720`).
- Teknik menggambar: beri `pathLength={1}`, `strokeDasharray={1}`, lalu `strokeDashoffset` dari 1 ke 0 dengan `interpolate`. Garis tampak ditulis dari awal sampai akhir.
- Tangan bergetar: titik jalur digeser kecil dengan `random("kunci" + Math.floor(frame / 4))` (selisih 2-3 px), sehingga garis bergetar sekitar 8 kali per detik. Jangan pakai `Math.random`.
- Gambar satu per satu sesuai urutan penjelasan: judul, garis dasar, benda, lalu penekanan (garis bawah, panah, garis kecepatan).
- Benda bergerak boleh meluncur setelah selesai digambar; isyaratkan gerak dengan garis pendek di belakangnya.
- Teks pakai `fontFamily` bergaya tulisan tangan sebagai string CSS, contoh `'Segoe Print', 'Comic Sans MS', cursive`.
- Hindari: isi warna penuh, gradien, bayangan, foto, terlalu banyak objek dalam satu layar.
- Biarkan gambar terakhir tetap di layar; semua garis selesai sebelum frame terakhir.

Contoh lengkap yang lolos pemeriksaan ada di `whiteboard.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
