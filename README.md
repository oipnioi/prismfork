<div align="center">

# PrismFork (vibecode btw)

**Unified Minecraft Java & Bedrock Launcher** *(Fork of [PrismLauncher](https://github.com/PrismLauncher/PrismLauncher))*

[![Build (Windows-MSVC)](https://github.com/oipnioi/prismfork/actions/workflows/build.yml/badge.svg)](https://github.com/oipnioi/prismfork/actions/workflows/build.yml)
![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?style=flat-square)
![Qt](https://img.shields.io/badge/Qt-6.10%2B-41CD52?style=flat-square)
![License](https://img.shields.io/badge/License-GPL--3.0-blue?style=flat-square)

[English](#english) · [Tiếng Việt](#tiếng-việt)

</div>

---

## Preview / Screenshots

<p align="center">
  <img src="docs/images/prismfork-preview.svg" alt="PrismFork Unified UI Preview" width="100%" />
</p>

---

## English

**PrismFork** is a fork of PrismLauncher redesigned with a dark obsidian + emerald UI (`#0B0B0F` / `#10B981`), bringing **Minecraft: Java Edition** and **Minecraft: Bedrock Edition** together in a single launcher.

### Key Features

| Area | Capabilities |
| :--- | :--- |
| **Unified Editions** | Manage and launch both **Java Edition** and **Bedrock Edition** (GDK & UWP) from one library with `All / Java / Bedrock` filters and instant search. |
| **Bedrock Version Catalog** | Fetch online **Release** and **Preview** Bedrock catalogs, filter by channel/status/package type, and download/install GDK (`.msixvc`) or UWP (`.appx`) packages. |
| **Separated Accounts** | Independent **Java OAuth (MSA)** account management and **Windows Xbox WAM** integration for Bedrock without mixing credentials. |
| **Modern Hero UI** | Left navigation rail, Hero Spotlight launch card, horizontal instance tiles with `JE` / `BE` badges, and a compact right-side `INSTANCE ACTIONS` dock. |

### Quick Start

1. Download the latest `Setup`, `Portable`, or `Release` archive from [GitHub Actions](https://github.com/oipnioi/prismfork/actions).
2. Launch `prismfork.exe` (window title **PrismFork**).
3. Click **+ Create / Download** to add a Java instance or pick a Bedrock Release/Preview version.
4. Select an instance and click **Launch** in the Hero Card.

### Build (Windows MSVC + CMake)

**Prerequisites:** Visual Studio 2022 (MSVC), CMake, Ninja, Qt 6 (`6.10+`), and `vcpkg`.

```powershell
cmake -S . -B build -G Ninja `
  -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_TOOLCHAIN_FILE="$env:VCPKG_ROOT/scripts/buildsystems/vcpkg.cmake"

cmake --build build --config Release
ctest --test-dir build --output-on-failure -C Release
```

---

## Tiếng Việt

**PrismFork** là bản fork của PrismLauncher với giao diện tối hiện đại (`#0B0B0F` / `#10B981`), hợp nhất **Minecraft: Java Edition** và **Minecraft: Bedrock Edition** trong cùng một launcher.

### Tính năng chính

| Nhóm tính năng | Mô tả |
| :--- | :--- |
| **Hỗ trợ đa phiên bản** | Quản lý và khởi chạy cả **Java Edition** lẫn **Bedrock Edition** (GDK & UWP) với bộ lọc `All / Java / Bedrock` và tìm kiếm nhanh. |
| **Kho phiên bản Bedrock** | Tải danh sách phiên bản Bedrock **Release** & **Preview** online, lọc theo nhánh/trạng thái/gói cài đặt, hỗ trợ tải và cài đặt gói GDK (`.msixvc`) hoặc UWP (`.appx`). |
| **Tài khoản tách biệt** | Quản lý riêng **Java OAuth (MSA)** và **Xbox WAM** trên Windows cho Bedrock, không xung đột phiên đăng nhập. |
| **Giao diện Hero hiện đại** | Thanh điều hướng bên trái, Hero Spotlight Card, thẻ instance kèm nhãn `JE` / `BE` và dock `INSTANCE ACTIONS` gọn bên phải. |

### Sử dụng nhanh

1. Tải bản `Setup`, `Portable` hoặc `Release` mới nhất từ [GitHub Actions](https://github.com/oipnioi/prismfork/actions).
2. Mở `prismfork.exe` (tiêu đề **PrismFork**).
3. Bấm **+ Create / Download** để tạo instance Java hoặc chọn tải phiên bản Bedrock Release/Preview.
4. Chọn instance và bấm **Launch** trên Hero Card.

### Hướng dẫn Build (Windows MSVC + CMake)

**Yêu cầu:** Visual Studio 2022 (MSVC), CMake, Ninja, Qt 6 (`6.10+`) và `vcpkg`.

```powershell
cmake -S . -B build -G Ninja `
  -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_TOOLCHAIN_FILE="$env:VCPKG_ROOT/scripts/buildsystems/vcpkg.cmake"

cmake --build build --config Release
ctest --test-dir build --output-on-failure -C Release
```
