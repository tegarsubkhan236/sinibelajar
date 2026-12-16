# Gaya: Cartoon

Kartun ceria dengan garis tepi tebal, warna cerah, dan gerak yang lentur.

- Palet cerah dan jenuh: langit `#8fd3ff`, hijau `#5fc95f`, merah `#ff4d4d`, kuning `#ffd23f`, putih `#ffffff`; semua garis tepi satu warna gelap `#1d1d2b`.
- Setiap bentuk utama punya `stroke` tebal (sekitar 5 pada skala 720) dengan `strokeLinejoin="round"`; bentuk sederhana dan sedikit dibesar-besarkan.
- Pewarnaan datar dengan satu sorotan terang (garis putih atau warna lebih muda), tanpa gradien halus.
- Teknik squash and stretch: ukur kecepatan dari selisih posisi `at(frame + 1) - at(frame)`, lalu `scale(1 + k, 1 / (1 + k))` searah gerak (putar sumbu dulu dengan `rotate`, kembalikan sesudahnya). Benda memanjang saat cepat dan gepeng saat membentur.
- Setelah benturan, pantulkan kembali ke bentuk normal dengan `spring` yang `damping`-nya rendah (sekitar 4) agar bergoyang sebelum diam.
- Judul masuk dengan `spring` yang memantul (`damping` sekitar 6) dan sedikit miring; teks berlapis: isi kuning, garis tepi gelap (`stroke` + `paintOrder="stroke"`).
- Gerak punya antisipasi, aksi, lalu reaksi; jangan bergerak linear tanpa tekanan.
- Hindari: garis tipis, warna pucat, bayangan realistis, gerak kaku.
- Selesai dengan pose akhir yang jelas sebelum frame terakhir.

Contoh lengkap yang lolos pemeriksaan ada di `cartoon.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
