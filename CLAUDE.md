# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

SiniBelajar is a Tauri 2 desktop app with a React 19 + TypeScript frontend built by Vite. It is being built task by task from the plan below; the screens and the narration and audio steps exist, the video and combine steps are not wired yet.

## Planned product

Implementation plan: `docs/superpowers/plans/2026-12-15-sinibelajar.md`.

Design doc: `docs/superpowers/specs/2026-12-15-sinibelajar-design.md`. Animation is generated as Remotion code and rendered locally.

A desktop app that generates educational animation videos:

- A **workspace** holds AI prompt rules; each **project** in it uses those rules.
- A project holds the narration text, the text-to-speech audio, the generated video and the final video with audio.
- The user's only input per project is a prompt for the narration. After that they step through: generate TTS, generate video, combine video and audio.
- TTS uses [Fish Audio](https://fish.audio/). Its API key is a secret: never write it into source files, this file or git.

Skills: `superpowers` (brainstorming, then writing-plans, before building features), `frontend-design` for UI work, `claude-api` for any LLM integration, and the Remotion skills in `.claude/skills/` (start with `remotion-best-practices`) for animation and rendering work.

## Commands

Package manager is npm.

```sh
npm run tauri dev      # run the desktop app (starts Vite itself, then compiles Rust)
npm run tauri build    # production bundles/installers
npm run dev            # frontend only, in a browser; invoke() calls fail without the Tauri shell
npm run build          # type-check (tsc) + Vite build to dist/
npx tsc --noEmit       # type-check only
```

Rust, run from `src-tauri/`:

```sh
cargo check
cargo test <name>      # run a single test by name filter
cargo clippy
cargo fmt
```

The frontend has no test runner or linter; TypeScript checking is limited to `strict`, `noUnusedLocals` and `noUnusedParameters`.

The render engine in `renderer/` is a separate Node project (Remotion, scene validator):

```sh
cd renderer && npm install
node --test                                  # all; render.test.mjs really renders (first run downloads Chrome)
node --test validate.test.mjs                # fast, validator only
node render.mjs <check|render> <job.json>    # how the Rust side calls it; see the header of render.mjs
```

## Architecture

The app is two programs talking over Tauri IPC:

- **Frontend** (`src/`) runs in the system webview. It calls Rust with `invoke("command_name", { args })` from `@tauri-apps/api/core`.
- **Backend** (`src-tauri/`) holds commands and plugin setup in `src/lib.rs`. `src/main.rs` only calls `sinibelajar_lib::run()`, so that the same entry point also serves mobile builds; put logic in the library.

Changes that span both sides:

- **New command:** write a `#[tauri::command]` function and add it to the `generate_handler![...]` list in `lib.rs`. There is one `invoke_handler`; a second call replaces the first.
- **New plugin:** add the crate in `src-tauri/Cargo.toml`, the JS package in `package.json`, register it with `.plugin(...)` in `lib.rs`, and grant its permissions in `src-tauri/capabilities/default.json`. A missing permission only shows up at runtime, as a rejected `invoke`.
- **New window:** capabilities are scoped by window label and currently cover only `main`.

`src-tauri/tauri.conf.json` ties the two builds together: it runs `npm run dev` / `npm run build`, loads `http://localhost:1420` in development and bundles `../dist` for release. The port is also fixed in `vite.config.ts` with `strictPort`, so change both together. Vite is set to ignore `src-tauri/` when watching.

`src-tauri/target/` and `src-tauri/gen/schemas/` are generated; don't edit them.
