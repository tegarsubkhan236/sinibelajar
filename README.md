# SiniBelajar

Aplikasi desktop (Windows) untuk membuat video animasi edukasi. Anda hanya menulis prompt narasi; aplikasi menyusun adegan, membuat suara, menganimasikan, lalu menggabungkannya menjadi satu video.

## Cara kerja

1. **Workspace** menyimpan aturan prompt (narasi, gaya visual, bahasa, rasio video, suara). Setiap **project** di dalamnya memakai aturan itu.
2. Di project, jalankan tujuh langkah berurutan:
   1. **Narasi**: Claude menyusun adegan dari prompt Anda.
   2. **Aktor**: hanya untuk workspace dengan "Percakapan antar tokoh". Tiap tokoh dihubungkan ke aktor workspace (penampilan, sifat, suara Fish Audio sendiri) dan digambar. Untuk narasi biasa langkah ini langsung selesai.
   3. **Suara**: Fish Audio membacakan tiap adegan (pada percakapan, tiap kalimat dengan suara aktornya).
   4. **Video**: Claude menulis animasi (kode Remotion) per adegan, lalu dirender di komputer ini. Durasi tiap adegan mengikuti suaranya.
   5. **Gabung**: ffmpeg menyatukan video dan suara menjadi `final.mp4`.
   6. **Caption**: Claude menulis tiga pilihan judul, hook, deskripsi, dan hashtag untuk memposting video. Anda pilih satu, edit, lalu salin.
   7. **Unggah**: video akhir dan caption terpilih diunggah ke channel YouTube yang terhubung. Pilih Pribadi, Tidak publik, Publik, atau jadwalkan tayang.
3. Hasil: video 720p, 30 fps (16:9, 9:16 atau 1:1).

Mengubah langkah sebelumnya menandai langkah sesudahnya "usang" sampai dijalankan ulang.

## Video anak: lagu

Nyalakan "Untuk anak (YouTube Kids)" di project, maka videonya berupa lagu anak, tanpa narasi dan tanpa suara Fish Audio:

1. **Lirik lagu**: tulis tema lagunya, lalu Claude menulis lagu anak baru (judul, gaya musik, lirik per bagian). Lagu anak terkenal tidak dipakai karena hak ciptanya masih berlaku.
2. **Lagu**: salin gaya musik dan lirik, buat lagunya di [AI Song Maker](https://www.aisongmaker.io/id/tools/lyrics-to-song) ("Lirik ke Lagu"), unduh, lalu unggah filenya. Aplikasi menebak kapan tiap bagian mulai dinyanyikan; dengarkan lagunya lalu betulkan detiknya, kemudian tekan "Pakai lagu".
3. Video, gabung, caption, dan unggah berjalan seperti biasa. Lirik muncul di layar per baris (waktunya perkiraan di dalam tiap bagian), dan video diunggah sebagai "dibuat untuk anak".

Menurut halaman harga AI Song Maker (19 Des 2026), lagu dari paket gratis hanya untuk pemakaian pribadi nonkomersial dan harus mencantumkan AI Song Maker; untuk video yang dimonetisasi perlu paket berbayar (Basic mulai $10,49 per bulan).

## Gaya animasi: Dunia 3D

Semua video memakai satu gaya, **Dunia 3D**, seperti video penjelas di YouTube Shorts: kota, tanah, air, dan potongan tanah 3D dengan kamera yang bergerak pelan, judul kecil di pojok kiri atas, label penunjuk, kartu angka, dan teks kuning besar kata demi kata yang mengikuti suara.

- Semua benda 3D dibuat dari kode (bentuk dasar dan tekstur yang dihitung), tanpa file model, gambar, atau font dari luar, jadi tidak ada lisensi aset.
- Teks kata demi kata dibuat aplikasi dari narasi. Fish Audio tidak memberi waktu per kata, jadi waktunya diperkirakan dari panjang kata; pada percakapan, tiap kalimat tetap mengikuti waktu suaranya sendiri.
- Bentuk video tetap diatur per workspace: 16:9 (bawaan), 9:16 untuk Shorts, atau 1:1.
- Workspace dan project lama tetap terbuka. Pilihan gaya lamanya diabaikan, dan semua adegan lama ditulis ulang sekali menjadi 3D saat video dibuat lagi. Aturan visual bawaan lama ("Gaya datar dan bersih, ...") dikosongkan karena bertentangan dengan 3D.
- Gambar aktor tetap 2D dan ditempel di atas adegan 3D. Aktor yang digambar Claude akan digambar ulang sekali; gambar aktor yang Anda unggah tidak berubah.
- Adegan 3D butuh WebGL di Chrome yang dipakai Remotion. Di laptop tanpa GPU yang cocok, render bisa lebih lambat.

Claude membaca panduan gaya, contoh adegan, dan skill Remotion sebelum menulis tiap adegan. Pembacaan dibatasi hanya ke folder itu. Di **Pengaturan** ada sakelar "Claude membaca skill" (aktif secara bawaan); bila dimatikan, isi file yang sama ditempel ke prompt tanpa alat apa pun. Catatan biaya (diukur pada satu adegan kecil, sebelum gaya 3D): mode membaca sekitar $0,068, 5 giliran, 7,5 detik; mode tempel sekitar $0,0066, 2 giliran, 3,9 detik.

## Fitur yang sudah dihapus

Mesin Lemo (sinematik), aset Lottie (LottieFiles), gambar aktor dari Gemini, dan pilihan 13 gaya animasi sudah dihapus. Semua video dibuat dengan Remotion dalam gaya Dunia 3D.

- Workspace dan project lama tetap terbuka. Workspace yang dulu memakai Lemo otomatis memakai Remotion.
- Project yang videonya dibuat dengan Lemo perlu dibuat videonya lagi: jalankan **Suara** (bila belum ada), **Video**, lalu **Gabung**. Narasi dan aktor tetap.
- Adegan yang dulu memakai animasi Lottie ditulis ulang saat video dibuat lagi. Video yang sudah jadi tidak berubah sampai dibuat ulang.
- Sisa lama yang tidak dipakai lagi dan boleh Anda hapus sendiri: folder `lemo-opuscar` dan `lottie` di `%APPDATA%\com.tegarsubkhan236.sinibelajar\`, serta entri `lottiefiles-refresh-token` dan `gemini.sinibelajar` di Windows Credential Manager (Kredensial Windows). Kunci Gemini juga bisa dicabut di Google AI Studio.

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

Aplikasi membuat thumbnail (`thumbnail.jpg`) sendiri. Urutannya, yang pertama berhasil yang dipakai:

1. Gambar Anda sendiri, bila diunggah di panel Thumbnail project.
2. Gambar 3D: setelah langkah Caption, Claude merancang satu adegan Dunia 3D khusus thumbnail dengan 2-5 kata teks besar (sekitar $0,01-0,04 per rancangan). Teksnya bisa Anda ubah tanpa biaya Claude; "Buat ulang gambar 3D" meminta rancangan baru.
3. Bila gagal: satu frame dari video dengan judul caption di atasnya.

Ukurannya 1920x1080, atau 1080x1920 untuk Shorts. Gambar ini tampil sebagai sampul pemutar, ikut di paket ekspor, dan dipasang ke YouTube saat mengunggah. YouTube hanya menerima thumbnail kustom dari channel yang sudah diverifikasi (nomor telepon); kalau ditolak, video tetap terunggah dan alasannya ditampilkan.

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
