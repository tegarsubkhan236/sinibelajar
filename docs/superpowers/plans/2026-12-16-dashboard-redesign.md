# Redesign Dashboard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ubah tampilan SiniBelajar menjadi dashboard terang (sidebar, topbar, Beranda, stepper project) tanpa mengubah logika pipeline atau Rust.

**Architecture:** Fungsi murni untuk status pipeline hidup di `src/lib/pipeline.ts` dan diuji dengan `node --test` (Node 26 membuang tipe sendiri). Rangka baru (`Sidebar`, `Topbar`) dipasang di `App.tsx`; halaman diubah satu per satu. Tiap commit menjaga aplikasi tetap jalan: token lama dipertahankan sebagai alias sampai tugas terakhir.

**Tech Stack:** React 19, TypeScript strict, Vite, Tauri 2 (hanya `tauri.conf.json`), `@fontsource-variable/inter`.

**Spec:** `docs/superpowers/specs/2026-12-16-dashboard-redesign-design.md`

## Global Constraints

- Hanya desktop. Tidak ada Android, tidak ada mode gelap (`color-scheme: light`).
- Tidak ada perubahan Rust, `api.ts`, format file project, atau teks UI Indonesia yang ada (kecuali yang disebut di tugas).
- Token: `--bg #F5F6F8`, `--surface #FFFFFF`, `--ink #172033`, `--ink-soft #5B6577`, `--line #E3E6EC`, `--accent #2F54EB`, `--accent-bg #EEF2FF`, `--ok #1E8E5A`, `--ok-bg #E6F5EE`, `--warn #B7791F`, `--warn-bg #FDF3DC`, `--danger #C0392B`.
- Inter variabel, teks 13-14px, judul halaman 19-22px/600, angka statistik `font-variant-numeric: tabular-nums`. Radius kartu 10px, kontrol 7px. Hijau/kuning/merah hanya untuk status; biru hanya untuk aksi dan lokasi aktif.
- Tanpa library komponen atau chart. Ikon: karakter atau SVG kecil inline.
- `View.page = "library"` tetap menjadi nama halaman Beranda.
- Verifikasi: `npx tsc --noEmit`, `npm run build`, `node --test src/lib/`. Jangan stage `CLAUDE.md` (aturan pengguna: tidak pernah di-commit). Tanpa baris Co-Authored-By di pesan commit.
- `src-tauri/target/` dan `src-tauri/gen/schemas/` jangan disentuh.

## Review Focus

1. Tidak ada workspace, atau workspace tanpa project: Beranda menampilkan angka 0 dan ajakan membuat workspace, bukan tabel kosong atau galat. (Task 5)
2. Offline atau belum login YouTube (`listChannelVideos` gagal atau `rows` kosong): kartu views dan terunggah menampilkan "–", tabel project tetap tampil. (Task 1 dan 5)
3. `listProjects` gagal untuk satu workspace (folder hilang): workspace lain tetap tampil. (Task 5)
4. Nama workspace/project sangat panjang: dipotong dengan elipsis di sidebar, tabel, dan breadcrumb, tidak merusak tata letak. (Task 4 dan 5)
5. Job berjalan di project A saat pengguna di halaman lain: indikator topbar tampil dan membuka project A; hilang saat job selesai. Di project A, langkah yang berjalan terpilih otomatis. (Task 4 dan 6)

---

## File Structure

| Berkas | Tanggung jawab |
|---|---|
| `src/lib/pipeline.ts` (baru) | Fungsi murni: status project, urutan, sel pipeline, total Beranda, langkah awal |
| `src/lib/pipeline.test.mjs` (baru) | Tes `node --test` untuk di atas |
| `src/dev/mockTauri.ts` (baru) | Tiruan `invoke` untuk pemeriksaan visual, hanya saat `DEV` dan `?mock=` |
| `src/components/ui.tsx` (baru) | `StatCard`, `StatusPill`, `PipelineDots` (tampilan saja) |
| `src/components/Sidebar.tsx`, `Topbar.tsx` (baru) | Rangka |
| `src/components/Stepper.tsx` (baru) | Stepper enam langkah |
| `src/components/StepCard.tsx` | Jadi panel langkah (tanpa nomor/garis margin) |
| `src/App.tsx`, `src/main.tsx`, `src/App.css` | Rangka, font, token, gaya |
| `src/pages/*.tsx` | Beranda, Project, Workspace, Channel |
| `src-tauri/tauri.conf.json` | Ukuran jendela |

---

### Task 1: Fungsi status pipeline

**Files:**
- Create: `src/lib/pipeline.ts`
- Test: `src/lib/pipeline.test.mjs`

**Interfaces:**
- Produces (semua murni, hanya `import type` dari `../api`):

```ts
export type Cell = "done" | "run" | "stale" | "empty";
export type Tone = "run" | "fail" | "warn" | "ok" | "idle" | "done";
export interface ProjectStatus { label: string; tone: Tone; rank: number }

export function stepsDone(p: Project): number;
export function pipelineCells(p: Project, running: Step | null): Cell[];      // urutan STEPS
export function projectStatus(p: Project, running: Step | null): ProjectStatus;
export function sortByAttention<T extends { project: Project; running: Step | null; name: string }>(rows: T[]): T[];
export function channelTotals(rows: ChannelRow[]): { uploaded: number; views: number | null };
export function initialStep(p: Project, running: Step | null): Step;
```

Aturan `projectStatus` (urutan cek, hasil `label`/`tone`/`rank`): `running !== null` → "Berjalan"/`run`/0; ada langkah dengan `error` → "Gagal"/`fail`/1; ada langkah `stale` → "Perlu dibuat ulang"/`warn`/2; `caption` done dan `upload` bukan done → "Siap diunggah"/`ok`/3; keenam done → "Terunggah"/`done`/5; selain itu "Belum selesai"/`idle`/4. `sortByAttention` mengurutkan rank naik, lalu `name` tanpa peka huruf besar, tidak mengubah array asli. `channelTotals`: `uploaded` = jumlah baris dengan `missing === false`; `views` = jumlah `stats.views` baris yang punya `stats`, atau `null` bila tidak ada satu pun baris bernilai `stats`. `initialStep`: `running` bila ada; kalau tidak, langkah pertama yang bukan `done`; kalau semua done, `"upload"`.

- [ ] **Step 1: Tulis tes yang gagal** di `pipeline.test.mjs` (`node:test`, `assert/strict`, impor `./pipeline.ts`). Bantu dengan `proj(statuses, errors = {})` yang membuat `Project` palsu. Nama tes dan asersinya:
  - `status berjalan menang atas semuanya`: project dengan error dan `running="video"` → `{label:"Berjalan", rank:0}`.
  - `gagal lebih dulu dari perlu dibuat ulang`: ada `error` di `audio` dan `stale` di `video` → "Gagal".
  - `siap diunggah`: lima pertama done, upload empty → "Siap diunggah"; keenam done → "Terunggah".
  - `belum selesai`: hanya narration done → "Belum selesai", `stepsDone` = 1.
  - `sel pipeline`: `running="video"` pada video `empty` → `["done","done","run","empty","empty","empty"]`; `stale` → `"stale"`.
  - `urutan perhatian`: baris Terunggah "A", Berjalan "Z", Siap diunggah "M" → Z, M, A; input tidak berubah.
  - `total channel kosong`: `[]` → `{uploaded:0, views:null}`; baris tanpa `stats` saja → `views:null`; dua baris `stats.views` 10 dan 5 serta satu `missing:true` tanpa stats → `{uploaded:2, views:15}`.
  - `langkah awal`: running dipilih; kalau tidak, langkah pertama non-done; semua done → `"upload"`.
- [ ] **Step 2: Jalankan** `node --test src/lib/` — Expected: FAIL (modul tidak ada).
- [ ] **Step 3: Implementasikan** `src/lib/pipeline.ts` sesuai Interfaces. `STEPS` diimpor sebagai nilai dari `../api` **tidak boleh** (menarik Tauri); definisikan urutan langkah lokal sebagai `const ORDER: Step[]` di berkas ini.
- [ ] **Step 4: Jalankan** `node --test src/lib/` dan `npx tsc --noEmit` — Expected: semua tes PASS, tsc tanpa galat.
- [ ] **Step 5: Commit** `git add src/lib/pipeline.ts src/lib/pipeline.test.mjs && git commit -m "feat: pipeline status helpers for the dashboard"`

---

### Task 2: Tiruan Tauri untuk pemeriksaan visual

**Files:**
- Create: `src/dev/mockTauri.ts`
- Modify: `src/main.tsx`, `src/App.tsx` (hanya prop `initialView`)

**Interfaces:**
- Produces: `export function installMock(scenario: "full" | "empty" | "offline"): void` memasang `window.__TAURI_INTERNALS__` (`invoke`, `transformCallback`, `convertFileSrc`) dan mengembalikan data contoh per nama perintah di `api.ts`; perintah tak dikenal mengembalikan `null` dan `console.warn`. `export function devRoute(): View | null` membaca `?view=library|channel|workspace|project` (workspace/project memakai id `ws1` / `p1`).
- `App` menerima `{ initialView?: View }`, dipakai sebagai nilai awal `useState<View>`.
- Data `full`: 3 workspace, 6 project dengan status campuran (satu berjalan lewat event `job-progress` tidak perlu; cukup status `steps`), 3 baris channel dengan `stats`. `empty`: tanpa workspace. `offline`: `list_channel_videos` ditolak dengan string galat; `get_youtube_status` tanpa channel.

- [ ] **Step 1: Implementasikan** `mockTauri.ts` dengan fixture di atas. Nama panjang: satu workspace dan satu project bernama ±70 karakter (untuk Review Focus 4).
- [ ] **Step 2: Sambungkan di `main.tsx`**: bila `import.meta.env.DEV` dan `?mock=` ada, `await import("./dev/mockTauri")`, panggil `installMock`, lalu render `<App initialView={devRoute() ?? undefined} />`. Pada build produksi blok ini tidak boleh ikut (pastikan lewat `import.meta.env.DEV` statik).
- [ ] **Step 3: Verifikasi.** Jalankan `npm run dev` di latar. Lalu `"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --headless=new --disable-gpu --window-size=1280,800 --virtual-time-budget=4000 --screenshot=<scratchpad>\base.png "http://localhost:1420/?mock=full"` dan baca gambarnya. Expected: halaman Library lama tampil dengan data contoh, tanpa galat konsol. `npm run build` lalu `grep -c "mockTauri" dist/assets/*.js` — Expected: 0.
- [ ] **Step 4: Commit** `git add src/dev src/main.tsx src/App.tsx && git commit -m "feat: dev-only Tauri mock for visual checks"`

---

### Task 3: Token, font, dan ukuran jendela

**Files:**
- Modify: `package.json`, `package-lock.json`, `src/main.tsx`, `src/App.css` (blok `:root` dan dasar), `src-tauri/tauri.conf.json`

**Interfaces:**
- Produces: variabel CSS baru (nama persis dari Global Constraints) ditambah `--font`, `--radius-card: 10px`, `--radius-ctl: 7px`. Variabel lama (`--paper`, `--paper-2`, `--ink`, `--ink-soft`, `--rule`, `--margin`, `--pencil`, `--pencil-ink`, `--done`, `--danger`, `--font-body`, `--font-display`, `--radius`) tetap ada sebagai alias ke nilai baru agar kode lama tetap tampil benar; dihapus di Task 8.

- [ ] **Step 1:** `npm install @fontsource-variable/inter`; di `main.tsx` tambahkan `import "@fontsource-variable/inter";` sebelum `./App`.
- [ ] **Step 2:** Di `App.css` ganti blok `:root` dengan token baru plus alias lama; hapus blok `@media (prefers-color-scheme: dark)`; `color-scheme: light`; `body` memakai `font: 14px/1.5 "Inter Variable", "Segoe UI", system-ui, sans-serif`. `h1` 22px/600, `h2` 17px, `h3` 15px.
- [ ] **Step 3:** Restyle `.btn` (radius 7px, garis `--line`, latar `--surface`), `.btn-primary` (latar `--accent`, teks putih), `.btn-quiet`, `input/select/textarea` (garis `--line`, radius 7px, fokus: cincin `--accent`), `.dialog` (putih, radius 10px, garis tipis). `:focus-visible` memakai `--accent`.
- [ ] **Step 4:** Di `tauri.conf.json` set jendela `width: 1280`, `height: 800`, `minWidth: 1000`, `minHeight: 640`.
- [ ] **Step 5: Verifikasi:** `npx tsc --noEmit`, `npm run build`, dan screenshot `?mock=full&view=project` serta `&view=library`. Expected: berhasil; warna terang biru-abu, tidak ada teks tak terbaca.
- [ ] **Step 6: Commit** `git add package.json package-lock.json src/main.tsx src/App.css src-tauri/tauri.conf.json && git commit -m "feat: light design tokens, Inter font, larger window"`

---

### Task 4: Sidebar dan topbar

**Files:**
- Create: `src/components/Sidebar.tsx`, `src/components/Topbar.tsx`
- Modify: `src/App.tsx`, `src/App.css`

**Interfaces:**
- Consumes: `View`, `Go`, `JobProgress`, `ToolStatus`, `Workspace`, `api.listWorkspaces`, `api.listProjects`.
- Produces:

```ts
export function Sidebar(props: {
  view: View; workspaces: Workspace[]; toolsMissing: ToolStatus[];
  go: Go; openSettings: () => void;
}): JSX.Element;
export function Topbar(props: {
  crumbs: { label: string; view?: View }[]; job: JobProgress | null; go: Go;
}): JSX.Element;
```

Perilaku: Sidebar lebar 200px, tetap; item Beranda, daftar workspace (nama dipotong elipsis, `title` berisi nama penuh), Channel, Pengaturan (tombol, bukan halaman), dan di dasar indikator alat: titik hijau + "Semua alat siap" bila `toolsMissing` kosong; titik kuning + "{n} alat belum siap" bila tidak, klik membuka Pengaturan. Item aktif: latar `--accent-bg`, teks `--accent`. `Topbar` tinggi 44px: breadcrumb kiri (segmen dengan `view` bisa diklik, segmen terakhir tebal, elipsis), kanan indikator job saat `job !== null`: "{langkah}: {pesan}" dan bar progres `job.value`; klik → `go({page:"project", ws: job.workspace, project: job.project})`. Banner `.banner` lama dihapus dari `App.tsx`.

`App.tsx`: simpan `workspaces` (muat ulang saat `tick` berubah dan saat `view` berubah) dan `projectName` (bila `view.page==="project"`, `api.listProjects(view.ws)` lalu cari id; muat ulang saat `tick`). `crumbs`: Beranda → Beranda; Channel → Beranda / Channel; workspace → Beranda / {nama ws}; project → Beranda / {nama ws} / {nama project}. Area konten: `.page` tanpa `max-width: 880px` (maks 1180px, padding 24px), diletakkan di kolom kanan `display: grid; grid-template-columns: 200px 1fr`.

- [ ] **Step 1:** Tulis `Sidebar` dan `Topbar` sesuai Interfaces dengan CSS (`.shell`, `.sidebar`, `.nav-item`, `.nav-item.on`, `.topbar`, `.crumbs-bar`, `.job-chip`, `.tool-dot`); nama panjang: `min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap`.
- [ ] **Step 2:** Pasang di `App.tsx`; hapus `.topbar`/`.wordmark`/`.banner` lama dari JSX dan CSS.
- [ ] **Step 3: Verifikasi:** `npx tsc --noEmit`; screenshot `?mock=full&view=workspace` dan `?mock=full&view=project`. Expected: sidebar dan topbar tampil, nama 70 karakter terpotong tanpa melebar, breadcrumb project berisi tiga segmen.
- [ ] **Step 4: Commit** `git add src/components/Sidebar.tsx src/components/Topbar.tsx src/App.tsx src/App.css && git commit -m "feat: sidebar and topbar shell"`

---

### Task 5: Beranda

**Files:**
- Create: `src/components/ui.tsx`
- Modify: `src/pages/Library.tsx`, `src/App.tsx` (kirim `job` ke `Library`), `src/pages/WorkspacePage.tsx` (tombol "Hapus workspace"), `src/App.css`

**Interfaces:**
- Consumes: `projectStatus`, `pipelineCells`, `sortByAttention`, `channelTotals` (Task 1); `api.listWorkspaces`, `api.listProjects`, `api.listChannelVideos`.
- Produces di `ui.tsx`:

```ts
export function StatCard(p: { label: string; value: string }): JSX.Element;
export function StatusPill(p: { tone: Tone; children: string }): JSX.Element;      // tone dari pipeline.ts
export function PipelineDots(p: { cells: Cell[] }): JSX.Element;                   // 6 batang 16x5px
```

`Library({ go, job, tick }: { go: Go; job: JobProgress | null; tick: number })`. Isi: judul "Beranda" dan tombol "Workspace baru" (membuka form inline dengan satu input nama dan "Buat workspace", memakai logika `create()` dan `DEFAULT_NARRATION_RULES` yang sudah ada, lalu `go` ke workspace baru); empat `StatCard` (Workspace, Project, Video terunggah, Total views; angka diformat `Intl.NumberFormat("id-ID")`, "–" bila `views`/`uploaded` tidak ada karena channel gagal); kartu "Project" berisi tabel kolom Project, Workspace, Pipeline (`PipelineDots`), Status (`StatusPill`), diurut `sortByAttention`; `running` baris = `job.step` bila `job?.project === id`, jika tidak `null`. Klik baris → halaman project. Data dimuat dengan `Promise.allSettled` per workspace; workspace yang gagal dilewati. Kosong (tanpa workspace): kartu ajakan "Belum ada workspace. Buat satu untuk mulai." dengan tombol yang sama; angka tetap 0.

Penghapusan workspace dipindah dari daftar Beranda ke `WorkspacePage` (tombol quiet "Hapus workspace" di header, konfirmasi `window.confirm` yang sama, lalu `go({page:"library"})`).

- [ ] **Step 1:** Tulis `ui.tsx` dan CSS (`.stat-grid`, `.stat`, `.pill-run|fail|warn|ok|idle|done` dengan warna token, `.dots`, `.table`, `.table tr.click:hover`).
- [ ] **Step 2:** Tulis ulang `Library.tsx` sesuai di atas; sambungkan `job` dan `tick` dari `App.tsx`.
- [ ] **Step 3:** Pindahkan hapus workspace ke `WorkspacePage`.
- [ ] **Step 4: Verifikasi** dengan tiga screenshot: `?mock=full` (empat kartu terisi, tabel berurutan perhatian), `?mock=empty` (angka 0, ajakan, tanpa galat), `?mock=offline` (kartu views/terunggah "–", tabel tetap ada). Cek konsol bersih. `npx tsc --noEmit`.
- [ ] **Step 5: Commit** `git add src/components/ui.tsx src/pages src/App.tsx src/App.css && git commit -m "feat: dashboard home with stats and project table"`

---

### Task 6: Halaman project dengan stepper

**Files:**
- Create: `src/components/Stepper.tsx`
- Modify: `src/components/StepCard.tsx`, `src/pages/ProjectPage.tsx`, `src/App.css`

**Interfaces:**
- Consumes: `pipelineCells`, `initialStep` (Task 1); `Step`, `STEPS`.
- Produces:

```ts
export function Stepper(p: {
  titles: Record<Step, string>; cells: Cell[]; selected: Step;
  onSelect: (s: Step) => void;
}): JSX.Element;   // <nav aria-label="Langkah">, tombol per langkah, aria-current="step" pada terpilih
```

`Stepper`: lingkaran 26px (✓ untuk `done`, nomor untuk lainnya), garis penghubung hijau setelah langkah `done`; warna: `done` hijau, `run` biru dengan cincin, `stale` kuning, `empty` abu; terpilih: judul tebal dan cincin biru.

`StepCard` tetap menerima props yang sama, tetapi `index` tidak lagi dirender sebagai tanda margin: tampil sebagai panel (`.panel`: kartu putih, judul `h3`, pil status memakai warna token, petunjuk, anak, progres, galat, tombol). Hapus `.step-mark`, `.sheet`.

`ProjectPage`: header (`h1` nama project, kanan: tombol "Ekspor" bila `exportPackage` tersedia sesuai kode sekarang atau tetap di `UploadPanel` — **jangan** menambah fitur baru; hanya "Jalankan semua"/"Hentikan antrean" dan teks bantuannya dipindah ke header sebagai tombol dengan teks bantuan di `title`). Di bawahnya `Stepper`, lalu grid dua kolom `1.25fr 1fr`. Kolom kiri: **hanya** `StepCard` langkah terpilih (`sel`) dengan semua anak (`children`) yang ada sekarang, kecuali dua pemutar video yang dipindah ke kanan. Kolom kanan "Pratinjau": `<video>` `final.mp4` bila `final_version !== null`, kalau tidak `video.mp4` bila `video_version !== null`, kalau tidak kotak "Video akan tampil di sini"; tombol "Buka folder" (logika `revealItemInDir` yang sama) bila ada final; daftar fakta: Mesin (Remotion/Lemo), Bentuk (aspect workspace; simpan `Workspace` utuh dari `listWorkspaces` yang sudah dipanggil), Suara (`{n} file, {m:ss}` dari `view.audio`), Adegan (`scenes.length`); `fallback_scenes` notice tetap di bawah pratinjau.

State: `const [sel, setSel] = useState<Step | null>(null)`; nilai efektif `sel ?? initialStep(project, runningStep)` sehingga terpilih otomatis sebelum pengguna mengeklik. Efek: saat `job?.project === id` dan `job.step` berubah, `setSel(job.step)`. Mengganti project (`key={view.project}` sudah ada) mereset.

- [ ] **Step 1:** Tulis `Stepper` dan CSS-nya.
- [ ] **Step 2:** Ubah `StepCard` menjadi panel; hapus gaya `.sheet/.step/.step-mark` yang tak terpakai lagi (sisakan `.step-error`, `.progress`, `.notice`, `.scenes`, `.tracks`).
- [ ] **Step 3:** Ubah `ProjectPage` sesuai di atas; pertahankan seluruh logika `run`, `startChain`, `stopChain`, `autoSteps`, `LemoConfirm`, konfirmasi unggah ulang, `CaptionEditor`, `UploadPanel`, dan catatan Lemo gagal.
- [ ] **Step 4: Verifikasi:** `npx tsc --noEmit`, `npm run build`. Screenshot `?mock=full&view=project` untuk project: (a) campuran done/stale (langkah awal = pertama non-done), (b) semua done (terpilih Unggah), (c) berjalan: tambahkan dispatch event `job-progress` di mock bila perlu agar stepper menunjukkan `run` dan topbar menampilkan chip. Expected: satu panel di kiri, pratinjau di kanan, tidak ada enam kartu bertumpuk. Klik tiap langkah mengganti panel. Periksa manual di mock: tombol "Buat narasi" nonaktif saat prompt kosong.
- [ ] **Step 5: Commit** `git add src/components/Stepper.tsx src/components/StepCard.tsx src/pages/ProjectPage.tsx src/App.css && git commit -m "feat: project page with stepper and preview panel"`

---

### Task 7: Halaman Workspace

**Files:**
- Modify: `src/pages/WorkspacePage.tsx`, `src/App.css`

**Interfaces:**
- Consumes: `stepsDone`, `projectStatus`, `pipelineCells`, `StatusPill`, `PipelineDots`.

Tata letak: header (`h1` nama workspace, tombol "Hapus workspace" dari Task 5 di kanan); grid dua kolom: kiri formulir aturan (seluruh isi `<form className="rules">` yang sekarang, tidak berubah fungsinya, dibungkus kartu putih), kanan kartu "Project": form tambah project (input + "Buat project") dan tabel project (nama, `PipelineDots`, `StatusPill`, tombol "Hapus"), klik nama membuka project. Ganti `doneCount` dan teks "{n} dari 4 langkah selesai" dengan `stepsDone(p)` dan "dari 6". Kolom kanan `position: sticky; top: 16px`. Hapus `crumbs` dari halaman ini (topbar menggantikan).

- [ ] **Step 1:** Ubah JSX dan CSS (`.ws-grid`, `.card`, `.card-head`).
- [ ] **Step 2: Verifikasi:** `npx tsc --noEmit`; screenshot `?mock=full&view=workspace` pada 1280px dan 1000px lebar. Expected: dua kolom, kolom pemilih gaya/suara tidak meluap, pada 1000px tetap terbaca (boleh satu kolom).
- [ ] **Step 3: Commit** `git add src/pages/WorkspacePage.tsx src/App.css && git commit -m "feat: workspace page two-column layout"`

---

### Task 8: Channel, komponen sisa, dan pembersihan

**Files:**
- Modify: `src/pages/ChannelPage.tsx`, `src/components/{SettingsDialog,StylePicker,VoicePicker,CaptionEditor,UploadPanel,LemoPicker,LemoSetup,LemoConfirm}.tsx` (hanya bila kelasnya perlu berubah), `src/App.css`

**Interfaces:**
- Consumes: `StatusPill`, token baru.

- [ ] **Step 1: Channel:** hapus `crumbs`; header dengan `h1` "Channel", teks "Terakhir diperbarui…" dan tombol "Segarkan" di kanan; tabel memakai gaya `.table` dari Task 5; status privasi sebagai `StatusPill` (Publik `ok`, Tidak publik `idle`, Pribadi `idle`, Terjadwal `warn`, Tidak ditemukan `fail`); video paling banyak ditonton diberi `StatusPill tone="ok"` "Paling banyak ditonton" menggantikan `.best-tag`. Kartu `learning` tetap sebagai kartu info (`.notice`).
- [ ] **Step 2: Komponen sisa:** gaya `.style-card`, `.voice`, `.lemo-card`, `.tab`, `.upload`, `.dialog` memakai token baru: latar putih, garis `--line`, kartu terpilih garis `--accent` dengan latar `--accent-bg`, radius 10px/7px. Tidak ada perubahan perilaku atau teks.
- [ ] **Step 3: Pembersihan:** hapus alias token lama dari `:root`; ganti semua pemakaian `--paper`, `--paper-2`, `--rule`, `--margin`, `--pencil`, `--pencil-ink`, `--done`, `--font-body`, `--font-display`, `--radius` di `App.css` dan berkas `.tsx` (inline style) dengan token baru; hapus kelas mati (`.crumbs`, `.crumb`, `.sheet`, `.row*`, `.inline-form` bila tak terpakai, `.best-tag`, `.channel-table .best`). Cek: `grep -rnE "\-\-(paper|rule|margin|pencil|done|font-body|font-display)\b" src` — Expected: kosong. `grep -n "prefers-color-scheme" src/App.css` — Expected: kosong.
- [ ] **Step 4: Verifikasi akhir:** `npx tsc --noEmit`; `npm run build`; `node --test src/lib/`; `cd src-tauri && cargo check` (memastikan `tauri.conf.json` valid). Screenshot seluruh halaman (`library`, `channel`, `workspace`, `project`, dialog Pengaturan lewat klik tidak bisa di headless; cukup periksa lewat `?mock=full&view=...` dan baca gaya dialog dari kode) dan periksa konsol tanpa galat. Perhatikan teks tak terbaca, elemen terpotong, dan kontras.
- [ ] **Step 5: Commit** `git add src && git commit -m "feat: channel page, remaining components and cleanup of the old theme"`

---

## Setelah selesai

Beri tahu pengguna: `CLAUDE.md` bagian arsitektur (tema "buku tulis", `Library`, `StepCard` bernomor) perlu disesuaikan, tetapi berkas itu tidak di-commit atas permintaan pengguna. Jalankan `npm run tauri dev` sekali oleh pengguna untuk memeriksa ukuran jendela dan font di aplikasi sungguhan; ini tidak bisa diotomatisasi dari sini.
