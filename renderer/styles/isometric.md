# Gaya: Isometric

Dunia miniatur yang dilihat dari sudut tetap 2:1; semua benda tampak seperti blok di atas lantai.

- Palet satu keluarga warna per benda dengan tiga nada: sisi atas paling terang, sisi kiri sedang, sisi kanan paling gelap. Contoh biru: `#4fa3d1`, `#2c6e91`, `#1f5470`; kuning: `#ffd77a`, `#f2b84b`, `#a87a22`; lantai `#cfdbe6`, latar `#e9f1f7`; benda utama `#e8574a`.
- Tanpa garis tepi; bentuk dibedakan oleh nada sisi. Bayangan: elips datar (rasio 2:1) berwarna gelap `opacity` sekitar 0.3.
- Proyeksi 2:1 lewat satu fungsi pembantu, `iso(x, y, z)` yang mengembalikan `[ox + x - y, oy + (x + y) / 2 - z]`; semua titik dihitung lewat fungsi ini, jangan menulis koordinat layar langsung.
- Gambar tiap benda sebagai poligon: sisi atas, sisi depan-kanan (y maksimum), sisi depan-kiri (x maksimum); urutkan dari belakang ke depan.
- Gerak: pindahkan benda dengan mengubah koordinat dunia (x, y, z) dan biarkan `iso` menghitung layar; gerak lurus sepanjang sumbu atau diagonal layar, bukan sembarang arah.
- Judul sederhana tanpa perspektif, masuk dengan fade dan geser kecil.
- Hindari: perspektif titik hilang, garis tepi hitam, campuran sudut pandang, sisi tanpa perbedaan nada.
- Selesai dengan pose diam yang jelas sebelum frame terakhir.

Contoh lengkap yang lolos pemeriksaan ada di `isometric.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
