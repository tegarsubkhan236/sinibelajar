# SiniBelajar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Aplikasi desktop Windows yang mengubah satu prompt menjadi video animasi edukasi bersuara lewat empat langkah: narasi, suara, video, gabung.

**Architecture:** Rust (Tauri 2) menyimpan library sebagai file biasa dan menjalankan tiap langkah di thread terpisah, memanggil Claude Code, Fish Audio, renderer Node + Remotion, dan FFmpeg. React hanya menampilkan data dan memanggil command.

**Tech Stack:** Tauri 2, Rust 2024, React 19 + TypeScript, Remotion 4.0.550, Node 26, FFmpeg, `ureq` 3, `keyring` 3, `sha2`.

**Spec:** `docs/superpowers/specs/2026-12-15-sinibelajar-design.md`

## Global Constraints

- Bawaan: bahasa Indonesia, 16:9 720p (1280x720) 30 fps; pilihan lain 9:16 (720x1280) dan 1:1 (720x720).
- API key hanya di Windows Credential Manager (service `sinibelajar`, user `fish-audio`). Tidak pernah ditulis ke file, log, pesan error, atau git.
- Claude Code dipanggil dengan `--safe-mode --tools "" --no-session-persistence --output-format json --json-schema <schema> --system-prompt <teks tetap>`; aturan dan prompt pengguna lewat **stdin**, bukan argumen.
- Kode adegan hanya boleh mengimpor `react` dan `remotion`, dan tidak pernah dimuat ke jendela aplikasi.
- Hasil baru ditulis ke `<project>/staging/` dulu; hasil lama diganti hanya setelah langkah berhasil.
- Semua command Tauri mengembalikan `Result<T, String>` dengan pesan berbahasa Indonesia. Semua proses anak memakai flag `CREATE_NO_WINDOW`.
- Commit tidak memakai baris `Co-Authored-By` atau atribusi Claude. `CLAUDE.md` tidak pernah di-commit.
- Uji otomatis tidak memanggil Claude atau Fish Audio.

## Review Focus

- Nama berisi karakter terlarang Windows (`IPA: Bab 1/2`): tetap bisa dibuat (Task 2).
- Prompt atau aturan panjang berisi kutip, backtick, baris baru: sampai utuh ke AI (Task 4).
- AI mengembalikan nol adegan atau narasi kosong: langkah gagal, hasil lama tetap ada (Task 4).
- Aplikasi ditutup di tengah langkah: saat dibuka lagi status dan hasil lama utuh (Task 2).
- Tombol ditekan dua kali atau project lain dijalankan saat ada job: ditolak dengan pesan (Task 3).

---

## Peta file

```
src-tauri/src/  model.rs pipeline.rs store.rs process.rs jobs.rs secrets.rs
                claude.rs narration.rs fish.rs tts.rs scenes.rs render.rs
                combine.rs commands.rs lib.rs
renderer/       package.json render.mjs validate.mjs Fallback.tsx validate.test.mjs
src/            api.ts App.tsx pages/{Library,Workspace,Project}.tsx components/{StepCard,Settings}.tsx
```

Semua uji Rust berupa `#[cfg(test)] mod tests` di file yang diuji, dijalankan dari `src-tauri/` dengan `cargo test <modul>`.

---

### Task 1: Fondasi (git, tipe data, status langkah)

**Files:** Modify `.gitignore`, `src-tauri/src/lib.rs`. Create `src-tauri/src/model.rs`, `src-tauri/src/pipeline.rs`.

**Interfaces (Produces):**
```rust
pub enum Aspect { Landscape, Portrait, Square }   // serde "16:9" | "9:16" | "1:1"
impl Aspect { pub fn size(&self) -> (u32, u32) }
pub struct Workspace { pub id: String, pub name: String, pub narration_rules: String,
    pub visual_rules: String, pub language: String, pub aspect: Aspect, pub voice_id: String }
pub enum Step { Narration, Audio, Video, Combine }          // serde lowercase
pub enum StepStatus { Empty, Done, Stale }
pub struct StepState { pub status: StepStatus, pub error: Option<String> }
pub struct Steps { pub narration: StepState, pub audio: StepState, pub video: StepState, pub combine: StepState }
pub struct Project { pub id: String, pub name: String, pub prompt: String,
    pub steps: Steps, pub fallback_scenes: Vec<usize> }
pub struct Scene { pub title: String, pub narration: String, pub visual: String }
pub struct AudioTrack { pub file: String, pub duration_secs: f64 }
// pipeline.rs
pub fn can_run(s: &Steps, step: Step) -> bool;
pub fn succeed(s: &mut Steps, step: Step);
pub fn fail(s: &mut Steps, step: Step, message: String);
```

- [ ] **Step 1:** `git init`; tambahkan `CLAUDE.md`, `.claude/settings.local.json`, `renderer/node_modules`, `renderer/.jobs` ke `.gitignore`. Verifikasi: `git status` tidak menampilkan `CLAUDE.md`. Commit kondisi awal: `chore: initial scaffold and design docs`.
- [ ] **Step 2:** Tulis uji di `pipeline.rs`:
  - `narration_can_always_run`: `can_run(&Steps::default(), Step::Narration)`.
  - `step_locked_until_previous_done`: Audio `false` saat narasi `Empty` atau `Stale`, `true` saat `Done`.
  - `rerun_marks_later_steps_stale`: semua `Done`, `succeed(Audio)` → video dan combine `Stale`, narasi tetap `Done`; langkah `Empty` tetap `Empty`.
  - `failure_keeps_previous_result`: `fail(Video, "x")` pada video `Done` → status tetap `Done`, `error == Some("x")`.
- [ ] **Step 3:** `cargo test pipeline` → gagal kompilasi.
- [ ] **Step 4:** Implementasikan tipe (derive `Serialize, Deserialize, Clone`, `Default` untuk status) dan tiga fungsi.
- [ ] **Step 5:** `cargo test pipeline` → 4 lulus. Commit `feat: add data model and step status rules`.

### Task 2: Penyimpanan library

**Files:** Create `src-tauri/src/store.rs`.

**Interfaces:** Consumes Task 1. Produces:
```rust
pub struct Store { root: PathBuf }   // root = <app_data_dir>/library
impl Store {
  pub fn new(root: PathBuf) -> Store;
  pub fn list_workspaces(&self) -> Result<Vec<Workspace>, String>;
  pub fn save_workspace(&self, w: Workspace) -> Result<Workspace, String>;  // id kosong = buat baru
  pub fn delete_workspace(&self, ws: &str) -> Result<(), String>;
  pub fn list_projects(&self, ws: &str) -> Result<Vec<Project>, String>;
  pub fn create_project(&self, ws: &str, name: &str) -> Result<Project, String>;
  pub fn load_project(&self, ws: &str, id: &str) -> Result<Project, String>;
  pub fn save_project(&self, ws: &str, p: &Project) -> Result<(), String>;
  pub fn delete_project(&self, ws: &str, id: &str) -> Result<(), String>;
  pub fn project_dir(&self, ws: &str, id: &str) -> Result<PathBuf, String>;
  pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String>;
  pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String>; // tulis .tmp lalu rename
}
```
ID dibuat aplikasi (`[a-z0-9-]`, slug + akhiran waktu); nama asli hanya disimpan di JSON.

- [ ] **Step 1:** Uji (pakai `tempfile::tempdir()`):
  - `round_trips_workspace_and_project`.
  - `name_with_forbidden_chars_works`: nama `IPA: Bab 1/2` tersimpan utuh, id hanya `[a-z0-9-]`.
  - `rejects_traversal_id`: `project_dir("..", "x")` dan `project_dir("a", "..\\b")` → `Err`.
  - `leftover_staging_is_ignored`: folder `staging/` berisi file setengah jadi → `load_project` mengembalikan status semula.
  - `corrupt_project_does_not_hide_others`: satu `project.json` rusak → `list_projects` tetap mengembalikan yang lain.
- [ ] **Step 2:** `cargo test store` → gagal. **Step 3:** implementasi. **Step 4:** lulus. **Step 5:** commit `feat: add file library store`.

### Task 3: Proses eksternal, job, API key, cek alat

**Files:** Create `process.rs`, `jobs.rs`, `secrets.rs`.

**Interfaces (Produces):**
```rust
// jobs.rs
pub struct JobCtx { pub cancel: Arc<AtomicBool>, pub progress: Box<dyn Fn(f32, &str) + Send> }
pub struct Jobs(Mutex<Option<Arc<AtomicBool>>>);
impl Jobs { pub fn start(&self) -> Result<Arc<AtomicBool>, String>; pub fn finish(&self); pub fn cancel(&self); }
// process.rs
pub fn run(cmd: Command, stdin: Option<&str>, cancel: &AtomicBool, timeout: Duration,
           on_line: &mut dyn FnMut(&str)) -> Result<String, String>;   // Ok = stdout penuh
pub struct ToolStatus { pub name: String, pub ok: bool, pub hint: String }
pub fn check_tools(renderer_dir: &Path) -> Vec<ToolStatus>;  // claude, node, ffmpeg, ffprobe, renderer/node_modules
// secrets.rs
pub fn set_fish_key(key: &str) -> Result<(), String>;
pub fn get_fish_key() -> Result<Option<String>, String>;
```
Batal dan timeout mematikan pohon proses (`taskkill /T /F /PID <anak sendiri>`). stdin dan stdout dibaca di thread terpisah agar input besar tidak macet.

- [ ] **Step 1:** Uji: `second_job_rejected` (`start()` dua kali → `Err("Masih ada proses yang berjalan")`, setelah `finish()` boleh lagi); `run_passes_large_stdin` (`node -e` yang menyalin stdin, input 200 KB kembali utuh); `run_stops_on_cancel` (`node -e "setTimeout(()=>{},60000)"`, flag diset → `Err("Dibatalkan")` dalam < 5 detik); `run_reports_stderr_on_failure`.
- [ ] **Step 2:** gagal. **Step 3:** implementasi. **Step 4:** `cargo test process jobs` terpisah → lulus. **Step 5:** commit `feat: add process runner, job lock and secret storage`.

### Task 4: Langkah 1 — Narasi

**Files:** Create `claude.rs`, `narration.rs`.

**Interfaces:**
```rust
// claude.rs
pub fn ask(system: &str, stdin: &str, schema: &str, model: Option<&str>, cancel: &AtomicBool)
    -> Result<serde_json::Value, String>;                      // mengembalikan structured_output
pub fn parse_reply(stdout: &str) -> Result<serde_json::Value, String>;
// narration.rs
pub fn build_input(w: &Workspace, prompt: &str) -> String;
pub fn parse_scenes(v: serde_json::Value) -> Result<Vec<Scene>, String>;
pub fn run(store: &Store, ws: &str, id: &str, ctx: &JobCtx) -> Result<(), String>;  // tulis narration.json
```
Schema: `{"scenes":[{"title","narration","visual"}]}`, semua wajib. Timeout 10 menit. Balasan CLI (sudah dicek): JSON dengan `is_error` dan `structured_output`.

- [ ] **Step 1:** Uji: `parse_reply_reads_structured_output`; `parse_reply_surfaces_cli_error` (`is_error:true` → `Err` berisi `result`); `build_input_keeps_text_verbatim` (aturan berisi `"`, backtick, baris baru, `%PATH%` muncul utuh, beserta bahasa workspace); `rejects_empty_scenes` dan `rejects_blank_narration`.
- [ ] **Step 2:** gagal. **Step 3:** implementasi. **Step 4:** `cargo test narration` dan `cargo test claude` → lulus. **Step 5:** commit `feat: add narration step`.

### Task 5: Layar aplikasi (sudah bisa dipakai untuk narasi)

**Files:** Create `commands.rs`, `src/api.ts`, `src/pages/*.tsx`, `src/components/*.tsx`. Modify `lib.rs`, `App.tsx`, `App.css`, `index.html`; hapus `greet` dan aset template.

**Interfaces (Produces):**
```rust
list_workspaces, save_workspace, delete_workspace, list_projects, create_project, delete_project,
get_project(ws, id) -> ProjectView { project, scenes, audio, dir },
run_step(ws, id, step: Step, prompt: Option<String>), cancel_job(),
get_settings() -> Settings { tts_model, claude_model, has_fish_key },
save_settings(tts_model, claude_model, fish_key: Option<String>), check_tools()
```
`run_step` menolak bila `can_run` salah, menjalankan thread, lalu memanggil `succeed`/`fail`. Event: `job-progress {projectId, step, value, message}` dan `job-finished {projectId, step, error}`. `tts_model` bawaan `s3-pro`. `api.ts` memberi tipe TypeScript untuk semua command di atas. Frontend memanggil argumen dengan camelCase.

- [ ] **Step 1:** Pakai skill `frontend-design` sebelum menulis tampilan.
- [ ] **Step 2:** Command + `api.ts`. `npx tsc --noEmit` dan `cargo check` bersih.
- [ ] **Step 3:** Layar: daftar workspace; editor aturan workspace; daftar project; halaman project dengan 4 `StepCard` (terkunci/berjalan/selesai/usang/error, tombol Batal); Settings (API key bertipe password, tidak pernah ditampilkan kembali; pilihan model); peringatan alat yang hilang. Konfirmasi sebelum menghapus.
- [ ] **Step 4:** `npm run tauri dev`: buat workspace → project → prompt → Buat narasi → adegan tampil; tutup dan buka lagi, data tetap ada.
- [ ] **Step 5:** commit `feat: add workspace and project screens`.

### Task 6: Langkah 2 — Suara (Fish Audio)

**Files:** Create `fish.rs`, `tts.rs`, `combine.rs` (baru berisi `probe_duration`).

**Interfaces:**
```rust
pub fn request_body(text: &str, voice_id: &str) -> serde_json::Value;   // {text, reference_id?, format:"mp3"}
pub fn explain_status(status: u16) -> String;
pub fn synthesize(key: &str, model: &str, text: &str, voice_id: &str) -> Result<Vec<u8>, String>;
pub fn audio_name(index: usize, text: &str, voice_id: &str, model: &str) -> String; // scene-01-<8 hex sha256>.mp3
pub fn probe_duration(file: &Path) -> Result<f64, String>;              // ffprobe
pub fn run(store, ws, id, ctx) -> Result<(), String>;                   // tulis audio/ dan audio.json
```
`POST https://api.fish.audio/v1/tts`, header `Authorization: Bearer`, `model`. File yang namanya sudah ada tidak diminta ulang. 503 dicoba ulang 3 kali.

- [ ] **Step 1:** Cek ulang `https://docs.fish.audio/api-reference/endpoint/openapi-v1/text-to-speech.md`.
- [ ] **Step 2:** Uji: `body_omits_blank_voice`; `status_messages` (401 menyebut "API key", 402 menyebut "saldo"); `name_changes_with_text_voice_model`; `probe_reads_duration` (buat 2 detik hening dengan ffmpeg, hasil 2.0 ± 0.1).
- [ ] **Step 3:** gagal → implementasi → `cargo test fish tts combine` (satu per satu) lulus.
- [ ] **Step 4:** Tambah pemutar audio per adegan di StepCard; aktifkan asset protocol (`tauri.conf.json` `app.security.assetProtocol` scope `$APPDATA/library/**`, fitur crate `protocol-asset`).
- [ ] **Step 5:** Uji manual dengan key baru milik pengguna (dimasukkan lewat Settings). Commit `feat: add text-to-speech step`.

### Task 7: Renderer Node + Remotion

**Files:** Create semua file di `renderer/`.

**Interfaces (Produces):**
```
node render.mjs check <job.json>    # satu adegan: validasi, bundle, render still frame awal/tengah/akhir
node render.mjs render <job.json>   # semua adegan jadi satu MP4 h264 tanpa audio
job.json: { scenes: [{ file|null, title, narration, durationInFrames }], width, height, fps: 30, output }
stdout (satu JSON per baris): {"type":"progress","value":0..1} | {"type":"done"} | {"type":"error","message"}
export function validateScene(source: string): string[]   // validate.mjs; [] = lolos
```
`file: null` memakai `Fallback.tsx` (judul + narasi). Dependensi: `remotion`, `@remotion/bundler`, `@remotion/renderer` semuanya persis `4.0.550`, `react`, `react-dom`, `typescript@~6.0.3` (versi 7 tidak punya API JS yang dipakai validator). File job disalin ke `renderer/.jobs/<id>/` agar modul ter-resolve, lalu dihapus. `licenseKey: "free-license"`.

- [ ] **Step 1:** Baca skill `remotion-best-practices` (bagian saas/rendering dan markup).
- [ ] **Step 2:** `validate.test.mjs` (`node --test`): adegan sah lolos, termasuk `xmlns="http://www.w3.org/2000/svg"`; ditolak: impor `fs`, `require(`, `import()`, `export * from`, `fetch`, `process`, `window`, `document`, `globalThis`, `eval`, `Function`, impor `Img`/`Audio`/`Video`/`OffthreadVideo`/`IFrame`/`staticFile` dari `remotion`, tanpa default export.
- [ ] **Step 3:** gagal → tulis `validate.mjs` dengan parser TypeScript (periksa AST, bukan regex) → lulus.
- [ ] **Step 4:** `render.mjs` + `Fallback.tsx`. Verifikasi: job dua adegan fallback @ 60 frame menghasilkan MP4; `ffprobe` menunjukkan 1280x720, 4.0 detik, tanpa stream audio.
- [ ] **Step 5:** commit `feat: add remotion renderer`.

### Task 8: Langkah 3 — Video

**Files:** Create `scenes.rs`, `render.rs`.

**Interfaces:**
```rust
pub fn frames(duration_secs: f64) -> u32;                  // ceil(d * 30), minimal 1
pub fn build_scene_input(w: &Workspace, s: &Scene, frames: u32, previous_error: Option<&str>) -> String;
pub fn generate_with_retry(gen: impl FnMut(Option<&str>) -> Result<String, String>,
                           check: impl FnMut(&str) -> Result<(), String>) -> Result<Option<String>, String>;
                           // maksimal 3 percobaan; Ok(None) = pakai fallback
pub fn run(store, ws, id, ctx) -> Result<(), String>;      // tulis scenes/*.tsx, video.mp4, fallback_scenes
```
Instruksi sistem untuk AI: satu komponen `export default function Scene()`, animasi hanya lewat `useCurrentFrame`/`interpolate`/`spring` (tanpa CSS transition), ukuran dari `useVideoConfig`, grafis dengan SVG dan CSS, teks terbaca, gaya mengikuti aturan visual. Gangguan layanan AI (bukan kode salah) menggagalkan langkah, tidak memicu fallback.

- [ ] **Step 1:** Uji: `frames_rounds_up` (2.01 → 61); `retry_sends_previous_error` (gagal sekali lalu lolos; percobaan kedua menerima pesan error); `falls_back_after_three` (→ `Ok(None)`, 3 panggilan); `ai_outage_is_error` (`gen` mengembalikan `Err` → `Err`).
- [ ] **Step 2:** gagal → implementasi → `cargo test scenes` lulus.
- [ ] **Step 3:** Pratinjau `video.mp4`, progres persen, penanda adegan fallback di layar.
- [ ] **Step 4:** Uji manual: project 3 adegan menghasilkan video. Commit `feat: add video generation step`.

### Task 9: Langkah 4 — Gabung

**Files:** Modify `combine.rs`.

**Interfaces:**
```rust
pub fn ffmpeg_args(video: &Path, audio: &[(PathBuf, u32)], out: &Path) -> Vec<String>;  // (file, frames)
pub fn run(store, ws, id, ctx) -> Result<(), String>;                                   // tulis final.mp4
```
Tiap audio dipanjangkan ke durasi adegannya supaya tidak bergeser: `[i:a]apad=whole_dur=<frames/30>[ai]`, lalu `concat=n=N:v=0:a=1`; video di-`copy`, audio AAC 192k.

- [ ] **Step 1:** Uji: `pads_each_track_to_scene_length` (args memuat `apad=whole_dur=` sesuai frames dan `concat=n=2`); `muxed_file_has_both_streams` (video dan audio buatan ffmpeg; hasil punya 1 video + 1 audio, durasi sama ± 0.1).
- [ ] **Step 2:** gagal → implementasi → `cargo test combine` lulus.
- [ ] **Step 3:** Pemutar `final.mp4` dan tombol "Buka folder" (`revealItemInDir`).
- [ ] **Step 4:** commit `feat: add combine step`.

### Task 10: Uji ujung-ke-ujung dan dokumentasi

- [ ] **Step 1:** Jalankan semua: `cargo test`, `cargo clippy`, `node --test` (di `renderer/`), `npm run build`. Semua bersih.
- [ ] **Step 2:** Di `npm run tauri dev`: workspace baru → prompt → empat langkah → tonton `final.mp4`; suara harus pas dengan adegan.
- [ ] **Step 3:** Uji gagal: API key salah, batal saat render, ubah narasi setelah video jadi (langkah berikutnya "usang").
- [ ] **Step 4:** `npm run tauri build`, jalankan hasil installer di komputer ini (renderer dibaca dari folder repo).
- [ ] **Step 5:** Perbarui `CLAUDE.md` (hapus bagian template dan "not yet approved", tambah arsitektur pipeline) dan `README.md`. Commit `docs: update readme`.
