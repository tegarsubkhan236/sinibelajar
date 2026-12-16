# Gaya: Motion Infographic

Data dan konsep dijelaskan lewat diagram kecil, batang, angka yang berhitung, dan label rapi.

- Palet gelap profesional: latar `#0f172a`, kartu `#1e293b`, jalur `#334155`, teks `#e2e8f0`, label `#94a3b8`; aksen biru `#38bdf8`, kuning `#fbbf24`, hijau `#34d399` (satu aksen per data).
- Bentuk bersih: persegi membulat (`rx`), garis tipis 2-3 px, tanpa tekstur dan tanpa bayangan berat.
- Tata letak dua bagian: ilustrasi atau diagram di satu sisi, panel data di sisi lain. Judul besar di kiri atas dengan garis aksen pendek di bawahnya.
- Batang: lebar `rect` = lebar penuh dikali nilai, dari `interpolate`; letakkan di atas jalur abu-abu gelap sebagai latar.
- Angka berhitung: nilai dari progres yang sama dengan animasi (`(4.9 * tau).toFixed(1)`), beri `fontVariantNumeric: "tabular-nums"` agar lebar tidak melompat.
- Susun masuk bergantian: kartu dulu, lalu tiap baris dengan jeda 6 frame memakai `spring` (`damping` sekitar 18) untuk opacity dan geser pendek.
- Label singkat (satu kata plus satuan); ukuran: judul 34, nilai 28, label 14 (kali `min(width, height) / 720`).
- Hindari: ornamen dekoratif, lebih dari 3 warna aksen, angka tanpa satuan, grafik yang tidak terkait penjelasan.
- Semua batang dan angka mencapai nilai akhir sebelum frame terakhir, lalu diam.

Contoh lengkap yang lolos pemeriksaan ada di `motion-infographic.tsx`. Tiru strukturnya, jangan salin isinya mentah-mentah.
