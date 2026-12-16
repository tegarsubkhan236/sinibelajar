# Gaya: Anime

Mendekati gaya anime dengan SVG dan CSS saja: garis tebal, bayangan dua tingkat, garis kecepatan.

- Palet: langit `#7cc4ff` dan senja `#ffc6a8`, hijau `#4fa06a` (bayangan `#357a4f`), merah `#ff6b6b` (bayangan `#e23d52`), putih `#ffffff`; semua garis tepi satu warna gelap `#1b1b2f`.
- Garis tepi tegas (`stroke` sekitar 4 pada skala 720, `strokeLinejoin="round"`) pada benda utama; latar boleh tanpa garis.
- Pewarnaan cel: satu warna dasar, SATU warna bayangan yang keras (bentuk sabit dari path, tanpa gradien), dan satu bintik sorot putih. Arah cahaya sama di semua benda.
- Garis kecepatan: beberapa garis putih sejajar di belakang benda yang cepat; panjangnya dari selisih posisi `at(frame + 1) - at(frame)`, hilang saat benda berhenti.
- Gerak: percepatan tajam lalu berhenti mendadak; judul menyapu masuk dari tepi dengan latar miring gelap dan huruf miring tebal.
- Saat benturan beri satu denyut skala singkat dengan `spring` (`damping` sekitar 8), jangan bergoyang lama.
- Ini hanya pendekatan: tanpa mata, rambut, atau karakter yang rumit; fokus pada bentuk sederhana dan kontras.
- Hindari: gradien halus, garis tipis, bayangan lembut, warna pucat.
- Selesai dengan pose akhir yang jelas sebelum frame terakhir.

Contoh lengkap yang lolos pemeriksaan ada di `anime.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
