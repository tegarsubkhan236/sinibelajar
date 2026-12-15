# SiniBelajar: desain

Status: disetujui 2026-12-15.

## Tujuan

Aplikasi desktop untuk membuat video animasi edukasi secara rutin dengan gaya yang konsisten. Pengguna hanya menulis prompt narasi per project, lalu menekan langkah-langkah berikutnya secara berurutan.

**Berhasil jika:** dari satu prompt, tanpa mengedit kode atau file apa pun, keluar satu MP4 bersuara dengan adegan yang pas dengan narasinya.

## Cakupan

**Termasuk**
- Workspace berisi aturan AI. Project di dalam workspace memakai aturan itu.
- Tiap project menyimpan teks narasi, audio TTS, video tanpa suara, dan video final.
- Empat langkah: narasi → suara → video → gabung.
- Memutar audio dan video di aplikasi, serta membuka folder hasil.

**Tidak termasuk (v1)**
- Editor timeline, edit narasi atau adegan secara manual.
- Musik latar, subtitle, upload ke YouTube atau media sosial.
- Model video atau gambar AI.
- Distribusi ke orang lain. Targetnya komputer Windows milik sendiri.

**Gagal jika:** pengguna harus memperbaiki kode animasi sendiri, atau hasil satu langkah hilang hanya karena langkah berikutnya gagal.

## Pendekatan yang dipertimbangkan

| Cara | Kelebihan | Kekurangan |
|---|---|---|
| **A. Animasi dari kode (Remotion), dipilih** | Teks dan diagram akurat, durasi mengikuti suara, tanpa biaya per video selain AI dan TTS | Karakter kartun sulit dibuat hidup |
| B. Model video AI | Sinematik | Berbayar per detik, klip pendek, tulisan sering rusak |
| C. Gambar AI + gerak kamera | Gaya buku cerita | Gerakan terbatas, perlu API gambar |

## Alur

```
Workspace "IPA SMP"            Project "Fotosintesis"
├─ Aturan narasi               1. Narasi   [prompt…] [Buat]     ✔
├─ Aturan visual               2. Suara    [Buat suara]         ✔ ▶
├─ Bahasa, rasio               3. Video    [Buat video]         … 40%
└─ Voice ID Fish Audio         4. Gabung   [Gabungkan]          (terkunci)
```

1. **Narasi.** AI menerima aturan narasi + prompt, menghasilkan daftar adegan: judul, teks narasi, arahan visual.
2. **Suara.** Tiap adegan dikirim ke Fish Audio menjadi satu file audio. Durasinya diukur.
3. **Video.** AI menerima aturan visual, adegan, dan durasi, lalu menulis satu komponen animasi per adegan. Remotion merendernya menjadi MP4 tanpa suara.
4. **Gabung.** FFmpeg menyambung audio dan memasukkannya ke video.

Sebuah langkah baru terbuka setelah langkah sebelumnya berhasil. Membuat ulang satu langkah menandai semua langkah sesudahnya sebagai **usang**. File lama tidak dihapus sampai penggantinya berhasil dibuat.

## Keputusan teknis

Semua di bagian ini usulan saya, bisa diubah.

- **Aplikasi:** Tauri 2 + React (sudah ada). Rust menjalankan proses dan mengelola file.
- **AI:** Claude Code yang sudah terpasang, dipanggil non-interaktif (`claude -p`) dengan `--safe-mode` (tanpa plugin, hook, dan CLAUDE.md), `--tools ""` (tanpa akses file atau shell), dan `--json-schema` untuk keluaran terstruktur. Memakai kuota langganan, tanpa API key tambahan.
- **TTS:** Fish Audio `POST https://api.fish.audio/v1/tts`, model dipilih lewat header `model` (bawaan `s3-pro` menurut dokumentasi saat ini, bisa diganti di Settings), suara lewat `reference_id`. Nama model dan bentuk request dicek lagi ke dokumentasi saat implementasi.
- **Render:** folder `renderer/` berisi proyek Node + Remotion, dijalankan Rust sebagai proses terpisah dengan laporan progres.
- **Penyimpanan:** file biasa di folder data aplikasi, tanpa database.

```
library/<workspace>/workspace.json
library/<workspace>/<project>/project.json   (status tiap langkah)
                             /narration.json
                             /audio/scene-01.mp3 …
                             /scenes/Scene01.tsx …
                             /video.mp4
                             /final.mp4
```

- **API key:** disimpan di Windows Credential Manager lewat menu Settings. Tidak pernah ditulis ke file project, log, atau git.
- **Bawaan:** bahasa Indonesia, 16:9 720p (1280x720) 30 fps (bisa 9:16 atau 1:1, tetap 720 piksel pada sisi pendeknya), panjang video mengikuti aturan narasi.

## Kegagalan dan keamanan

- **Kode adegan gagal:** pesan error dikirim balik ke AI, dicoba ulang maksimal 2 kali. Jika masih gagal, adegan itu memakai template sederhana (judul + teks) dan ditandai di layar.
- **Kode buatan AI:** hanya boleh mengimpor `react` dan `remotion`, diperiksa sebelum dirender, dan tidak pernah dimuat ke jendela aplikasi. Pemeriksaan ini penyaring, bukan sandbox penuh.
- **TTS gagal** (key salah, saldo habis, jaringan): pesan yang jelas, adegan yang sudah jadi tidak dibuat ulang.
- **Alat hilang** (Claude Code, Node, FFmpeg): dicek saat aplikasi dibuka, dengan petunjuk cara memasang.
- Langkah yang berjalan bisa dibatalkan.

## Pengujian

Logika status, penyimpanan, penyusunan perintah, dan pemeriksa kode diuji otomatis tanpa memanggil AI atau Fish Audio. Satu uji ujung-ke-ujung manual memakai layanan asli.

## Diserahkan ke implementasi

Tata letak layar (memakai skill frontend-design), pustaka komponen animasi pembantu, struktur modul Rust dan React, serta isi instruksi sistem untuk AI (memakai skill Remotion).
