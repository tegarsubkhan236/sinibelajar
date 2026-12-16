# Gaya: Kertas Buku Tulis

Tampilan seperti halaman buku tulis yang rapi, tenang, dan mudah dibaca pelajar.

- Latar kertas `#f2f5fa`, tulisan tinta biru tua `#1b2a4a`.
- Garis margin merah `#d2493f` tipis di kiri (sekitar 56 px pada skala 720), tinggi penuh.
- Sorotan seperti stabilo pensil kuning `#ffd84d` di belakang kata kunci, bukan di atas teks.
- Teks besar: judul sekitar 56 px, isi sekitar 30 px (kali `min(width, height) / 720`), tebal sedang.
- Font hanya sebagai string CSS: `Bahnschrift, 'Segoe UI', sans-serif`. Jangan memuat berkas font.
- Garis tipis tinta untuk diagram: kotak, panah, dan garis bawah gaya tulisan tangan dari SVG.
- Gerak tenang: fade masuk sekitar 12 frame, elemen muncul satu per satu, garis tergambar perlahan.
- Hindari warna lain selain empat warna di atas (boleh turunan terang/gelapnya).
- Satu ide per layar, banyak ruang kosong, tidak ada hiasan yang mengganggu.
- Fade keluar sekitar 8 frame, selesai sebelum frame terakhir.

Contoh lengkap yang lolos pemeriksaan ada di `notebook.tsx`. Tiru strukturnya, ganti isinya.
