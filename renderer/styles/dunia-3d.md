# Gaya: Dunia 3D

Video penjelas 3D ala Shorts sains dan teknik: dunia 3D yang dibangun dari kode (gedung, tanah, air, pohon, jalan, potongan lapisan tanah), kamera yang bergerak pelan, judul adegan di kiri atas, label penunjuk ke bagian benda, dan kartu angka. Teks kata per kata (subtitle kuning) ditambahkan aplikasi sendiri: jangan menulis subtitle atau narasi di layar.

## Kerangka wajib
- `import { Adegan3D, ... } from "./dunia3d";` dan seluruh adegan adalah satu `<Adegan3D>`. Benda 3D menjadi anak `<Adegan3D>`.
- Boleh juga elemen React Three Fiber biasa di dalamnya (`<mesh>`, `<group>`, `<boxGeometry>`, `<meshStandardMaterial>` ...) dan impor bernama dari `three` (misalnya `Shape`, `Vector3`, `DoubleSide`). Pemuat berkas (`...Loader`) tidak boleh. `useFrame` tidak boleh: semua gerak dari `useCurrentFrame()`.
- Satuan dunia: 1 = 1 meter. Sumbu y ke atas. Tanah di y = 0.

## Props `<Adegan3D>`
- `kamera`: daftar kunci `{ frame, posisi: [x,y,z], lihat: [x,y,z], fov? }`. Kamera berpindah halus antar kunci. Pakai 2-4 kunci: buka lebar, lalu mendekat atau memutar ke bagian yang dibahas. Jangan gerak cepat.
- `langit`: "senja" (bawaan, hangat keemasan) | "siang" | "mendung" | "malam" (jendela gedung menyala).
- `kabut`: `[dekat, jauh]`, bawaan `[250, 1600]`.
- `judul`: `{ kategori, judul, tanda?, sumber? }`. `kategori` pendek huruf besar (misalnya "REKAYASA GEOTEKNIK"), `judul` 2-5 kata. `tanda` misalnya `["ILUSTRASI"]`, `["DIPERCEPAT"]`, `["SKALA DIPERBESAR"]`. `sumber` HANYA bila narasi menyebut sumbernya; jangan mengarang sumber.
- `label`: `[{ titik: [x,y,z], teks, sub?, mulai?, selesai?, sisi? }]`. Penunjuk kuning dari titik 3D ke kotak teks. Teks 1-4 kata. Maksimal 3 label sekaligus.
- `angka`: `[{ nilai: "340 m", keterangan: "panjang jembatan", titik? | pojok?, mulai?, selesai? }]`. Pakai hanya angka yang ada di narasi.
- `lapisan`: isi 2D di atas dunia 3D (misalnya `<Aktor>` bila ada).

## Benda siap pakai (semua `posisi` = tengah alas benda)
- `<Tanah ukuran? warna? />` rumput; `<Air posisi? ukuran={[w, d]} warna? />` air berkilau.
- `<Gedung posisi lebar dalam tinggi dinding? kaca? tinggiLantai? benih? rotasi? />` menara berjendela.
- `<KotaLatar pusat? radiusDalam? radiusLuar? jumlah? tinggiMin? tinggiMaks? benih? kosong={[derajatAwal, derajatAkhir]} />` kota latar.
- `<Pohon posisi tinggi? />`, `<Pepohonan pusat radius jumlah tinggi? benih? />`.
- `<Jalan dari={[x,z]} ke={[x,z]} lebar? mobil? />` jalan dengan mobil yang melaju.
- `<LapisanTanah posisi lebar panjang lapisan={[{ tebal, warna }]} tembus? />` potongan tanah ke bawah (fondasi, galian, tiang pancang). `tembus` 0.4-0.6 agar tiang di dalamnya terlihat. `<Tanah>` tidak terlihat dari bawah, jadi kamera boleh turun di bawah y = 0 untuk memperlihatkan potongan tanah.
- `<Kotak ukuran={[w,h,d]} posisi warna? kasar? logam? tembus? rotasi? />`, `<Silinder jari tinggi jariAtas? ... />`, `<Bola jari ... />`.
- `<Muncul mulai durasi? cara="tumbuh"|"naik"|"skala">...</Muncul>` membuat benda muncul (gedung tumbuh, tiang naik).
- `<Garis3D titik={[[x,y,z], ...]} warna? tebal? kemajuan={0..1} panah? />` jalur gaya, aliran, rute; `kemajuan` dari `interpolate`.

## Tampilan
- Realistis dan rapi, bukan kartun: warna alami (beton krem, kaca biru-abu, rumput hijau tua, tanah cokelat), cahaya senja hangat, bayangan nyata.
- Benda utama besar dan jelas di tengah. Untuk video tegak (9:16) letakkan kamera lebih jauh dan lebih tinggi agar benda tinggi muat; sisakan sepertiga bawah layar tanpa label (di situ subtitle).
- Tunjukkan cara kerja: potongan (cutaway), benda yang tumbuh bertahap, garis gaya bercahaya, kamera yang turun ke fondasi atau naik ke atap.
- Satu ide per adegan. Gerak dimulai dalam 15 frame pertama dan selesai sebelum frame terakhir.
- Jangan meniru bangunan atau logo milik orang lain persis; buat bentuk umum dari benda siap pakai.

Contoh lengkap yang lolos pemeriksaan ada di `dunia-3d.tsx`. Tiru strukturnya, jangan salin isinya.
