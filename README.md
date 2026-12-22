# PrismFork-RS — Unified Edition

Standalone **pure Rust + Tauri v2 + Vue 3 / TypeScript** rewrite of PrismFork.
Zero C, C++, Qt, or CMake code.

## Current Status: Phase 0 (Workspace Skeleton & UI Shell)
- `crates/prismfork-core`: Pure-Rust core library (reusable modules from `prismfork_core`: `archive_path`, `logs`, `murmur2`, `string_utils`, `updater`, `version`).
- `apps/desktop/src-tauri`: Tauri v2 shell with strict CSP, least-privilege capabilities, and typed IPC command (`get_launcher_info`).
- `apps/desktop`: Vue 3 + TypeScript + Vite + Tailwind CSS dark obsidian + emerald shell with EN/VI i18n (`vue-i18n`).
- `.github/workflows/ci.yml`: 3-OS CI (`Windows-MSVC`, `Linux x86_64`, `macOS Universal`).

## License
GPL-3.0-only
