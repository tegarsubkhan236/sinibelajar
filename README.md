# SiniBelajar

Aplikasi desktop (Windows) untuk membuat video animasi edukasi. Anda hanya menulis prompt narasi; aplikasi menyusun adegan, membuat suara, menganimasikan, lalu menggabungkannya menjadi satu video.

## Cara kerja

1. **Workspace** menyimpan aturan prompt (narasi, gaya visual, bahasa, rasio video, suara). Setiap **project** di dalamnya memakai aturan itu.
2. Di project, jalankan enam langkah berurutan:
   1. **Narasi**: Claude menyusun adegan dari prompt Anda.
   2. **Suara**: Fish Audio membacakan tiap adegan.
   3. **Video**: Claude menulis animasi (kode Remotion) per adegan, lalu dirender di komputer ini. Durasi tiap adegan mengikuti suaranya.
   4. **Gabung**: ffmpeg menyatukan video dan suara menjadi `final.mp4`.
   5. **Caption**: Claude menulis tiga pilihan judul, hook, deskripsi, dan hashtag untuk memposting video. Anda pilih satu, edit, lalu salin.
   6. **Unggah**: video akhir dan caption terpilih diunggah ke channel YouTube yang terhubung. Pilih Pribadi, Tidak publik, Publik, atau jadwalkan tayang.
3. Hasil: video 720p, 30 fps (16:9, 9:16 atau 1:1).

Mengubah langkah sebelumnya menandai langkah sesudahnya "usang" sampai dijalankan ulang.

## Gaya animasi

Di pengaturan workspace Anda memilih satu dari 13 gaya animasi (Flat Design, Cartoon, Anime, Realistic (semi-realistis), Stylized 3D, Low Poly, Isometric, Whiteboard, Paper Cutout, Pixel Art, Motion Infographic, Kertas Buku Tulis, Doodle Garis), masing-masing dengan pratinjau video berulang. Anime, Realistis, dan 3D Bergaya hanya mendekati gayanya, karena animasi dibuat dari kode tanpa gambar. Workspace lama tetap memakai aturannya sendiri ("custom") sampai Anda memilih gaya.

Untuk gaya yang dipilih, Claude membaca panduan gaya, contoh adegan, dan skill Remotion sebelum menulis tiap adegan. Pembacaan dibatasi hanya ke folder itu. Di **Pengaturan** ada sakelar "Claude membaca skill" (aktif secara bawaan); bila dimatikan, isi file yang sama ditempel ke prompt tanpa alat apa pun. Catatan biaya (diukur pada satu adegan kecil): mode membaca sekitar $0,068, 5 giliran, 7,5 detik; mode tempel sekitar $0,0066, 2 giliran, 3,9 detik. Jadi membaca sekitar 10 kali lebih mahal dan 2 kali lebih lama. Mengganti gaya membuat semua adegan dibuat ulang.

## Aset Lottie

Mesin Remotion selalu bisa memakai animasi Lottie (animasi kartun yang halus) di tiap adegan. Aset disimpan di **Pustaka aset**: cari animasi gratis LottieFiles di tab Cari, atau impor file Lottie (`.json`) sendiri dan pilih lisensinya. Saat membuat video, aplikasi memilih aset yang cocok untuk tiap adegan. Bila **LottieFiles** terhubung (Pengaturan, login dengan akun LottieFiles Anda di browser), aplikasi juga mencari dan mengunduh animasi baru sendiri, paling banyak 8 pencarian dan 24 unduhan per video. Bila belum terhubung atau sedang tidak bisa dihubungi, video tetap dibuat dengan aset yang ada, dan langkah video menuliskan alasannya. Paket ekspor menyertakan `aset-lisensi.txt` berisi daftar animasi yang dipakai dan lisensinya. Project lama menulis ulang semua adegannya satu kali agar bisa memakai aset.

## Mode Lemo (sinematik)

Di pengaturan workspace, **Mesin video** bisa diganti dari "Cepat (Remotion)" ke "Sinematik (Lemo)". Pada mode Lemo, Claude menulis dan menjalankan animasi sungguhan (canvas, WebGL) memakai pustaka [lemo-opuscar](https://github.com/lemomo-ai/lemo-opuscar), tanpa suara. Hasilnya jauh lebih hidup daripada SVG/CSS, tetapi lambat dan memakan kredit Claude.

- **Tanpa suara:** project di workspace Lemo tidak memakai langkah **Suara** dan **Gabung**. Teks narasi tampil di layar, dan tiap adegan berlangsung selama waktu membacanya (2,5 kata per detik ditambah jeda 1 detik, paling sedikit 3 detik). Langkah video langsung membuat video akhir, dengan efek suara film bila ada, lalu Anda bisa lanjut ke caption dan unggah.

- **Biaya dan waktu:** uji coba film 20 detik memakan sekitar 13 menit dan $2,26. Video yang lebih panjang bisa jauh lebih mahal. Batas biaya per video diatur di Pengaturan (bawaan $10); Claude berhenti bila batas tercapai. Proses tidak bisa dijeda, hanya dibatalkan.
- **Yang dibutuhkan selain di atas:** Git for Windows (`git` dan `sh`), Node.js 20+, ffmpeg 7+, dan Python 3.11+ atau `uv`. Pasang pustaka Lemo dari **Pengaturan > Mode Lemo**; semuanya masuk ke satu folder di samping `settings.json`, tidak ada yang dipasang ke seluruh sistem.
- **Izin:** Claude menjalankan perintah di komputer Anda (npm, browser, ffmpeg). Ia diminta bekerja hanya di folder Lemo, tetapi sistem tidak membatasinya. Anda harus mencentang izin di Pengaturan atau di dialog sebelum video pertama.
- **Lisensi:** kode Lemo berlisensi MIT, tetapi panduan gayanya (file `*.md`) berlisensi CC BY-NC 4.0. Aplikasi ini tidak menyertakan file Lemo; ia mengunduhnya ke komputer Anda atas perintah Anda. Menurut LICENSE Lemo, film yang Anda buat adalah milik Anda, termasuk untuk komersial. Baca LICENSE Lemo sendiri bila Anda berencana membagikan atau menjual pustakanya atau memakainya di produk komersial.

## Daftar suara

Pemilih suara menampilkan 5 suara per halaman. Pakai **Sebelumnya** dan **Berikutnya** untuk berpindah halaman; pencarian baru kembali ke halaman 1.

## Yang dibutuhkan

- Windows 10/11 dengan WebView2.
- [Node.js](https://nodejs.org/) 18 atau lebih baru, [Rust](https://rustup.rs/), dan [ffmpeg](https://ffmpeg.org/) (`ffmpeg` dan `ffprobe` ada di PATH).
- [Claude Code](https://claude.com/claude-code) terpasang dan sudah login (`claude` ada di PATH). Narasi dan animasi memakai pemakaian akun itu.
- API key [Fish Audio](https://fish.audio/). Isi lewat **Pengaturan**; disimpan di Windows Credential Manager, tidak pernah ditulis ke file proyek.

## Menghubungkan channel YouTube (opsional)

Dibuat sekali, gratis, sekitar 15 menit:

1. Di [Google Cloud Console](https://console.cloud.google.com/) buat project, lalu aktifkan **YouTube Data API v3**.
2. Di **OAuth consent screen** pilih External, isi nama aplikasi dan email, lalu tambahkan akun Google Anda sebagai Test user.
3. Di **Credentials** buat **OAuth client ID** bertipe **Desktop app**. Salin Client ID dan Client secret.
4. Di aplikasi: Pengaturan, isi kedua kunci itu, klik **Simpan kunci Google**, lalu **Hubungkan channel** dan setujui izin di browser.

Selama aplikasi Google berstatus Testing, login berlaku sekitar 7 hari lalu perlu dihubungkan lagi. Video yang diunggah lewat API dari proyek yang belum diaudit Google dapat dibatasi ke Private oleh YouTube, apa pun pilihan Anda di aplikasi, sampai proyek itu lolos [audit kepatuhan](https://developers.google.com/youtube/v3/guides/quota_and_compliance_audits). Satu unggahan memakai kuota API harian (bawaan 10.000 unit).

## Memantau video

Tombol **Channel** di bagian atas menampilkan video yang diunggah dari aplikasi ini beserta tayangan, suka, dan komentarnya. Tekan **Segarkan** untuk mengambil angka terbaru dari YouTube; angka terakhir tetap tersimpan untuk dilihat tanpa internet. Video dengan tayangan terbanyak diberi warna.

## Belajar dari video terbaik

Setelah minimal tiga video punya angka (tekan **Segarkan** di halaman Channel), judul dan hook dari tiga video yang paling banyak ditonton ditambahkan ke prompt narasi dan caption sebagai contoh gaya. Halaman Channel menampilkan contoh yang sedang dipakai. Matikan di **Pengaturan** bila tidak diinginkan. Dengan hanya beberapa video, angka tayangan masih banyak dipengaruhi kebetulan, jadi anggap ini petunjuk, bukan aturan.

## Unggah ulang

Kalau videonya belum berubah sejak diunggah, tombol di langkah Unggah menjadi **Perbarui di YouTube**: judul, deskripsi, hashtag, pengaturan, dan thumbnail diperbarui pada video yang sama, tanpa duplikat (memakai 50 unit kuota). Kalau video dibuat ulang, YouTube tidak bisa mengganti isinya, jadi tombolnya menjadi **Unggah video baru** dan video lama harus dihapus sendiri di YouTube Studio.

## Antrean dan ekspor

- **Jalankan semua** di halaman project menjalankan narasi sampai caption berurutan. Antrean berhenti bila ada langkah yang gagal atau dibatalkan. Langkah Unggah tetap Anda tekan sendiri.
- **Ekspor paket posting** (di kartu Unggah) menyalin video dan `caption.txt` ke folder `export` di project, lalu membukanya. Cocok untuk diposting manual atau ke aplikasi lain.
- Jadwal tayang ada di pilihan **Jadwalkan** pada langkah Unggah.

## Thumbnail

Setelah video atau gabungan selesai, aplikasi membuat thumbnail (`thumbnail.jpg`) sendiri tanpa memakai token Claude: satu frame dari video dipilih, lalu judul caption ditulis besar di atasnya dengan template tetap. Gambar ini tampil sebagai sampul pemutar, ikut di paket ekspor, dan dipasang ke YouTube saat mengunggah. YouTube hanya menerima thumbnail kustom dari channel yang sudah diverifikasi (nomor telepon); kalau ditolak, video tetap terunggah dan alasannya ditampilkan.

## Menjalankan

```sh
npm install
cd renderer && npm install && cd ..   # unduhan pertama termasuk Chrome untuk Remotion
npm run tauri dev
```

Aplikasi memeriksa semua alat itu saat dibuka dan menampilkan yang kurang di **Pengaturan**.

`npm run tauri build` membuat installer. Folder `renderer/` dibaca dari folder repo ini, jadi jangan dipindahkan setelah build.

## Data

Semua project disimpan sebagai file biasa di `%APPDATA%\com.tegarsubkhan236.sinibelajar\library\<workspace>\<project>\`: `narration.json`, `audio/`, `video.mp4`, `final.mp4`.

## Tes

```sh
cd src-tauri && cargo test && cargo clippy
cd renderer && node --test
npm run build
```

Panduan untuk pengembang ada di `CLAUDE.md`; rancangan dan rencana di `docs/superpowers/`.
