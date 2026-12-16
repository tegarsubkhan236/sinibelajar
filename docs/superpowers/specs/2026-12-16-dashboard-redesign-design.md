# Redesign dashboard: desain

Status: menunggu persetujuan.

## Tujuan

Mengubah tampilan SiniBelajar dari tema "buku tulis" satu kolom menjadi dashboard profesional berbasis warna terang. Pengguna melihat seluruh pekerjaannya (workspace, project, status pipeline, hasil di YouTube) dari satu tempat, dan progres job terlihat dari halaman mana pun.

**Berhasil jika:** dari Beranda pengguna bisa melihat project mana yang berjalan, siap diunggah, atau perlu dibuat ulang, tanpa membuka project satu per satu. Halaman project tidak lagi berupa enam kartu bertumpuk panjang. Semua fungsi lama tetap berjalan sama.

## Cakupan

**Termasuk**
- Token visual baru (warna, tipografi, jarak) dan penulisan ulang `App.css`.
- Rangka baru: sidebar kiri tetap, topbar dengan breadcrumb dan indikator job.
- Halaman Beranda baru, menggantikan `Library` sebagai halaman awal.
- Halaman project dengan stepper horizontal dan panel dua kolom.
- Halaman Workspace, Channel, Pengaturan, dan semua dialog diselaraskan gayanya.

**Tidak termasuk**
- Perubahan logika pipeline, job, API Rust, atau format file project.
- Mode gelap (dimatikan: `color-scheme: light`).
- Tampilan layar kecil atau Android. Target hanya desktop.
- Library komponen (Tailwind, shadcn) atau library chart.

**Gagal jika:** ada fungsi yang hilang atau berubah perilaku, teks Indonesia berubah tanpa alasan, atau tampilan jadi lebih ramai dari sekarang.

## Kendala

- Aplikasi Tauri 2 + React 19, TypeScript `strict`, `noUnusedLocals`. Tidak ada test runner frontend, jadi verifikasi lewat `npx tsc --noEmit`, `npm run build`, dan pemeriksaan visual dengan browser tanpa kepala terhadap `invoke` tiruan (cara yang sudah dipakai untuk layar Lemo).
- Teks UI tetap Bahasa Indonesia.
- Tidak ada perubahan Rust. Semua data Beranda sudah tersedia (lihat Data Beranda).

## Pendekatan yang dipertimbangkan

1. **Ganti gaya saja** (CSS dan token, struktur halaman tetap). Cepat, tapi hasilnya tetap satu kolom panjang, bukan dashboard.
2. **Gaya baru dan rangka baru** (dipilih). Tambah sidebar, Beranda, stepper. Logika tetap. Perubahan terbatas ke `App.tsx`, `Library`, `ProjectPage`, `StepCard`, dan CSS.
3. **Library komponen.** Konsisten, tapi dependensi besar untuk aplikasi yang sudah punya CSS rapi. Ditolak.

## Desain

### Token visual

| Nama | Nilai | Fungsi |
|---|---|---|
| `--bg` | `#F5F6F8` | Latar aplikasi |
| `--surface` | `#FFFFFF` | Kartu, sidebar, topbar |
| `--ink` | `#172033` | Teks utama |
| `--ink-soft` | `#5B6577` | Teks sekunder |
| `--line` | `#E3E6EC` | Batas |
| `--accent` / `--accent-bg` | `#2F54EB` / `#EEF2FF` | Tombol utama, item aktif, langkah berjalan |
| `--ok` / `--ok-bg` | `#1E8E5A` / `#E6F5EE` | Selesai |
| `--warn` / `--warn-bg` | `#B7791F` / `#FDF3DC` | Perlu dibuat ulang |
| `--danger` | `#C0392B` | Gagal |

Hijau, kuning, dan merah hanya untuk status. Aksen biru hanya untuk aksi dan lokasi aktif.

Tipografi: Inter variabel untuk semua teks, dibundel lewat `@fontsource-variable/inter` agar jalan tanpa internet. Angka statistik memakai `font-variant-numeric: tabular-nums`. Skala: judul halaman 19-22px/600, teks 13-14px, label kecil 11-12px. Radius kartu 10px, kontrol 7px. Bayangan hampir tidak dipakai; kartu dibatasi garis tipis.

### Rangka

```
┌─────────────┬──────────────────────────────────────────────┐
│ SiniBelajar │ breadcrumb                      [job berjalan]│
│ Beranda     ├──────────────────────────────────────────────┤
│ Workspace   │                                              │
│  · daftar   │                  konten                      │
│ Channel     │                                              │
│ Pengaturan  │                                              │
│ ● Alat: OK  │                                              │
└─────────────┴──────────────────────────────────────────────┘
```

- Sidebar 168-220px, tetap. Item aktif diberi latar `--accent-bg`. Daftar workspace di sidebar jadi pintasan. Indikator "Alat" di dasar menggantikan banner alat yang kurang: hijau bila siap, kuning bila ada yang belum siap, dan klik membuka Pengaturan.
- Topbar 44px: breadcrumb di kiri, indikator job di kanan (nama langkah, pesan, bar progres). Tampil hanya saat ada job; klik menuju project-nya.

### Halaman

**Beranda** (halaman awal, `View.page = "library"` dipertahankan agar navigasi lama tidak patah; isinya diganti)
- Judul, tombol "Workspace baru" (membuka form singkat dengan nama, sama seperti form sekarang).
- Empat kartu ringkasan: jumlah workspace, jumlah project, video terunggah, total views.
- Tabel project: nama, workspace, pipeline (enam batang kecil: hijau selesai, biru berjalan, abu belum, kuning perlu ulang), status berbentuk pil. Klik baris membuka project. Kosong: ajakan membuat workspace.

**Workspace:** form aturan di kolom kiri, daftar project berbentuk tabel di kolom kanan. Fungsi tidak berubah (pemilih gaya, suara, mesin video, Lemo).

**Project:** header dengan nama, "Ekspor", dan "Jalankan semua". Di bawahnya stepper enam langkah horizontal (hijau selesai, biru dengan cincin untuk langkah yang dipilih, kuning perlu ulang, abu terkunci). Langkah yang dipilih tampil di panel kiri (petunjuk, progres, galat, tombol, isi seperti daftar adegan, caption, opsi unggah). Panel kanan adalah pratinjau: pemutar video dan ringkasan (gaya, ukuran, jumlah suara). Langkah awal yang dipilih: langkah yang sedang berjalan, kalau tidak ada yang pertama belum selesai, kalau semua selesai langkah terakhir.

**Channel:** tabel video dengan views, likes, komentar; video terpopuler ditandai pil. Tombol Segarkan di header.

**Pengaturan dan dialog:** modal putih dengan batas tipis; kontrol form memakai gaya yang sama dengan halaman.

### Data Beranda (tanpa perubahan Rust)

- Workspace: `listWorkspaces`.
- Project dan status pipeline: `listProjects(workspace)` per workspace; setiap `Project` sudah memuat `steps` dengan status tiap langkah.
- Views dan video terunggah: `list_channel_videos` (dari cache `youtube-stats.json`, bisa kosong saat offline atau belum login; kartu menampilkan "–").
- Beranda dimuat ulang saat job selesai (`tick` yang sudah ada).

### Komponen

`StepCard` dipecah: stepper (baru, ringan, hanya tampilan) dan panel langkah (isi `StepCard` sekarang tanpa bingkai bernomor). `ProjectPage` tetap pemilik state dan logika; hanya susunan JSX dan class yang berubah. Komponen baru: `Sidebar`, `Topbar` (di `App.tsx` atau berkas sendiri), `Stepper`, `StatCard`, `StatusPill`.

## Urutan kerja yang disarankan

1. Token, font, dan reset CSS; matikan mode gelap.
2. Sidebar dan topbar di `App.tsx`; pindahkan banner alat ke sidebar.
3. Beranda.
4. Stepper dan panel di halaman project.
5. Workspace, Channel, Pengaturan, dialog.
6. Pemeriksaan visual dengan `invoke` tiruan; `tsc` dan `npm run build`.

## Keputusan saya (bukan dari Anda)

- **Urutan tabel Beranda:** project tidak punya cap waktu, jadi "terbaru" tidak bisa dihitung tanpa mengubah Rust. Tabel diurutkan menurut perlu perhatian dulu (berjalan, gagal, perlu ulang, siap diunggah), lalu nama. Judul kartu: "Project", bukan "Project terbaru". Alternatifnya menambah cap waktu di backend, ditunda.
- **Inter dibundel** sebagai satu dependensi baru. Alternatif: font sistem (Segoe UI Variable), tanpa dependensi, tampilan sedikit kurang seragam.
- **Nama `View.page = "library"` tetap**, hanya isi halamannya yang jadi Beranda, supaya kode navigasi tidak perlu diubah.
- **Warna aksen `#2F54EB`** diambil dari mockup yang sudah Anda setujui.

## Yang diserahkan ke pelaksana

Lebar pasti sidebar, ukuran tepat kartu, ikon (bisa karakter sederhana atau SVG kecil tanpa library), dan detail responsif di bawah 1000px lebar jendela (cukup tidak rusak; tidak perlu dirancang).
