# Gaya: Low Poly

Dunia dari segitiga datar; setiap sisi punya satu warna sendiri sehingga tampak berfaset.

- Palet satu keluarga warna per benda dengan 3 sampai 8 tingkat terang: tanah `#4a9d86`, `#368272`, `#2f7566`, `#245c50`; langit `#274b63`, `#1b3446`; benda utama `#ff9a8a`, `#e8574a`, `#a82d36`; sorot `#ffe29a`.
- Semua bentuk dibuat dari `<polygon>` segitiga (atau segi empat kecil) tanpa garis tepi dan tanpa gradien; sisi bersebelahan tidak boleh sama terang.
- Bayangan per sisi: tentukan satu arah cahaya, sisi menghadap cahaya paling terang, sisi membelakangi paling gelap.
- Benda bulat: segi banyak (misalnya 8) dari segitiga yang bertemu di pusat, tiap segitiga warna berbeda; putar seluruh kelompok dengan `rotate` agar faset berganti saat bergerak.
- Buat fungsi kecil `pt(i, k)` yang menghitung titik pada keliling untuk menyusun segitiga, bukan menulis koordinat satu per satu untuk benda bulat.
- Gerak: bersih dan linear atau ease; judul membesar halus dari skala 0.6 dengan bayangan datar bergeser 2px.
- Hindari: lengkung halus, gradien, garis tepi, segitiga yang terlalu banyak sehingga terlihat seperti kaca pecah.
- Selesai dengan pose diam yang jelas sebelum frame terakhir.

Contoh lengkap yang lolos pemeriksaan ada di `low-poly.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
