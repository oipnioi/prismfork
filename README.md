<div align="center">

# PrismFork

**Unified Minecraft Java & Bedrock Launcher** *(Fork of [Prism Launcher](https://github.com/PrismLauncher/PrismLauncher))*

[![Build](https://github.com/oipnioi/prismfork/actions/workflows/build.yml/badge.svg)](https://github.com/oipnioi/prismfork/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/oipnioi/prismfork?color=34d399&label=Release&style=flat-square)](https://github.com/oipnioi/prismfork/releases/latest)
![Platforms](https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%2012%2B%20%7C%20Linux-10b981?style=flat-square)
![Qt](https://img.shields.io/badge/Qt-6-41CD52?style=flat-square)
![Rust](https://img.shields.io/badge/Core-Rust-dea584?style=flat-square)
![License](https://img.shields.io/badge/License-GPL--3.0-blue?style=flat-square)

### [⬇ Download Website (oipnioi.github.io/prismfork)](https://oipnioi.github.io/prismfork/) · [GitHub Releases](https://github.com/oipnioi/prismfork/releases/latest)

[English](#english) · [Tiếng Việt](#tiếng-việt)

</div>

---

## Preview

<p align="center">
  <img src="site/preview-v2.png" alt="PrismFork Unified Edition Preview" width="100%" />
</p>

---

## English

**PrismFork** is a cross-platform fork of Prism Launcher featuring a dark obsidian + emerald UI (`#0B0D12` / `#34D399`), bringing **Minecraft: Java Edition** and **Minecraft: Bedrock Edition** together in one fast launcher powered by Qt 6 and a Rust core (`rust/prismfork_core`).

### Key Features

| Area | Capabilities |
| :--- | :--- |
| **Unified Java + Bedrock** | Manage and launch **Java Edition** and **Bedrock Edition** across **Windows 10/11**, **macOS 12+** (Universal), and **Linux x86_64** (`mcpelauncher` / Flatpak). |
| **Play Hub (Jump Back In)** | Dedicated sidebar tab scanning singleplayer Java worlds asynchronously with search, `Recent (7 days)` filter, and one-click Quick Play launch. |
| **Servers Hub** | Built-in local Java dedicated server manager with live console, command input, safe `server.properties` editor (preserves comments/unknown keys), world backups, `Join 127.0.0.1` Quick Play, and clean shutdown protection on exit. |
| **Co-op LAN Share** | **Co-op** button on the Hero Card detects tunnel mods (`e4mc` / `essential`), reads the latest `*.e4mc.link` join address safely from the log tail, and copies it in one click. |
| **One-Click Mod Bisect** | Binary-search crashing mod finder inside the instance `Mods` page with atomic state snapshots (`.prismfork_bisect.json`), path-traversal protection, and guaranteed rollback. |
| **Dynamic Hero & Playtime Stats** | Hero Card tints dynamically from the selected instance's icon (cached, toggleable via `DynamicHeroBackdrop`) alongside a **Playtime Dashboard** breaking down Java vs Bedrock hours. |
| **Bedrock Catalog & Injector** | Online **Release** / **Preview** Bedrock catalogs, GDK/UWP package management, and safe PE/DLL architecture validation. |
| **Hardened Rust Core** | `prismfork_core` accelerates parsers, archive-path validation, crash/log anonymization, and Bedrock helpers with `catch_unwind` FFI guards. |

### Download & Install

Use the official **[Download Website](https://oipnioi.github.io/prismfork/)** (auto-detects your OS) or grab binaries directly from **[Releases](https://github.com/oipnioi/prismfork/releases/latest)**:

- **Windows (x86-64):** `PrismFork-Windows-MSVC-Setup-*.exe` (or `Portable .zip`). *If SmartScreen warns on an unsigned build, click **More info → Run anyway**.*
- **macOS (Universal · 12+):** `PrismFork-macOS-*.dmg` (or `.zip`). *If Gatekeeper blocks an unsigned build, run:*
  ```bash
  xattr -cr /Applications/PrismFork.app
  ```
- **Linux (x86_64):** `PrismFork-Linux-x86_64.AppImage` (or `Portable .tar.gz`). *Make executable before launching:*
  ```bash
  chmod +x PrismFork-Linux-x86_64.AppImage
  ```

### Build from Source

**Prerequisites:** CMake `3.25+`, Ninja, Qt `6`, Rust toolchain (`cargo`), and platform dependencies (`vcpkg` on Windows MSVC).

```powershell
# Windows (MSVC)
cmake --preset windows_msvc
cmake --build --preset windows_msvc --config Release
cargo test --manifest-path rust/Cargo.toml
ctest --preset windows_msvc --build-config Release
```

---

## Tiếng Việt

**PrismFork** là bản fork đa nền tảng của Prism Launcher với giao diện tối emerald hiện đại (`#0B0D12` / `#34D399`), hợp nhất **Minecraft: Java Edition** và **Minecraft: Bedrock Edition** trong một ứng dụng Qt 6 nhẹ nhàng kết hợp lõi Rust (`rust/prismfork_core`).

### Tính năng chính

| Nhóm tính năng | Mô tả |
| :--- | :--- |
| **Java + Bedrock hợp nhất** | Quản lý và khởi chạy cả **Java Edition** lẫn **Bedrock Edition** trên **Windows 10/11**, **macOS 12+** (Universal) và **Linux x86_64** (`mcpelauncher` / Flatpak). |
| **Play Hub (Jump Back In)** | Tab riêng trên thanh bên tự động quét nền các world singleplayer Java, tìm kiếm nhanh, lọc `Recent (7 days)` và bấm đúp vào thẳng world (Quick Play). |
| **Servers Hub** | Tạo và quản lý dedicated server Java ngay trong launcher: console live, gửi lệnh trực tiếp, chỉnh `server.properties` an toàn (giữ comment/key cũ), backup world, nút `Join 127.0.0.1` và cảnh báo lưu world khi thoát app. |
| **Co-op LAN Share** | Nút **Co-op** trên Hero Card tự phát hiện mod tunnel (`e4mc` / `essential`), đọc an toàn địa chỉ `*.e4mc.link` từ cuối file log và sao chép 1 chạm. |
| **One-Click Mod Bisect** | Tìm mod gây crash bằng tìm kiếm nhị phân ngay trong trang `Mods`, lưu trạng thái atomic (`.prismfork_bisect.json`), chặn path traversal và khôi phục đầy đủ khi hủy/hoàn tất. |
| **Dynamic Hero & Playtime Stats** | Hero Card đổi màu nền động theo icon instance (có cache, bật/tắt qua `DynamicHeroBackdrop`) kèm bảng **Playtime Dashboard** thống kê giờ chơi Java vs Bedrock. |
| **Bedrock Catalog & Injector** | Tải danh mục Bedrock **Release / Preview**, quản lý gói GDK/UWP và kiểm tra kiến trúc PE/DLL an toàn. |
| **Lõi Rust (`prismfork_core`)** | Tăng tốc parser, kiểm tra đường dẫn nén (archive path), ẩn danh log và các hàm Bedrock với lớp bảo vệ `catch_unwind` qua FFI. |

### Tải xuống & Cài đặt

Tải nhanh tại **[Website tải xuống](https://oipnioi.github.io/prismfork/)** (tự nhận diện hệ điều hành) hoặc trực tiếp từ **[GitHub Releases](https://github.com/oipnioi/prismfork/releases/latest)**:

- **Windows (x86-64):** `PrismFork-Windows-MSVC-Setup-*.exe` (hoặc bản `Portable .zip`). *Nếu SmartScreen cảnh báo bản chưa ký, chọn **More info → Run anyway**.*
- **macOS (Universal · 12+):** `PrismFork-macOS-*.dmg` (hoặc `.zip`). *Nếu Gatekeeper chặn bản chưa ký, chạy:*
  ```bash
  xattr -cr /Applications/PrismFork.app
  ```
- **Linux (x86_64):** `PrismFork-Linux-x86_64.AppImage` (hoặc bản `Portable .tar.gz`). *Cấp quyền chạy trước khi mở:*
  ```bash
  chmod +x PrismFork-Linux-x86_64.AppImage
  ```

### Hướng dẫn Build

**Yêu cầu:** CMake `3.25+`, Ninja, Qt `6`, Rust (`cargo`) và thư viện nền tảng (`vcpkg` trên Windows MSVC).

```powershell
# Windows (MSVC)
cmake --preset windows_msvc
cmake --build --preset windows_msvc --config Release
cargo test --manifest-path rust/Cargo.toml
ctest --preset windows_msvc --build-config Release
```
