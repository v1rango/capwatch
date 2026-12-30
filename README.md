<div align="center">

# CapWatch

**A minimal black-and-white corner bar that shows the 5-hour and weekly quotas of your installed AI coding agents.**

Local-only · Zero telemetry · Cross-platform · 6 languages

<p>
  <img alt="Version" src="https://img.shields.io/badge/version-0.2.1-0a0a0a?style=flat-square" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.77%2B-0a0a0a?style=flat-square" />
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2.x-0a0a0a?style=flat-square" />
  <img alt="Platforms" src="https://img.shields.io/badge/Linux%20%7C%20macOS%20%7C%20Windows-supported-0a0a0a?style=flat-square" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-0a0a0a?style=flat-square" />
</p>

<img src="docs/demo.gif" alt="CapWatch Demo — Dark, Light, Persian RTL, and Settings" width="360" />

</div>

---

## Screenshots

| Dark Mode | Light Mode | Persian (RTL) | Settings (6 Languages) |
| :---: | :---: | :---: | :---: |
| <img src="docs/preview-dark.png" width="210" alt="Dark mode" /> | <img src="docs/preview-light.png" width="210" alt="Light mode" /> | <img src="docs/preview-fa.png" width="210" alt="Persian RTL" /> | <img src="docs/preview-settings.png" width="210" alt="Settings" /> |

---

## Highlights

- **Minimal Monochrome UI** — Distraction-free black & white aesthetic with Dark, Light, and System themes.
- **Official Local Agent Icons** — Crisp vector marks bundled locally inside `ui/icons/` (no external network requests).
- **Focused on Quota-Based Agents** — Built specifically for agents that expose real 5-hour / weekly / monthly rolling limits.
- **Honest Fidelity Badges** — Inspired by [Codenotch](https://github.com/vinzdg/codenotch), every row clearly states `Official`, `Derived`, `Local`, `Stale`, `Sign in`, or `Error`. No percentages are ever fabricated.
- **Smart Cross-Platform Anchoring** — Automatically respects the monitor `work_area()` (Windows taskbar, macOS Dock, Linux panels) and stays visible across workspaces/Spaces.
- **6 Languages Built-In** — Switch instantly from the header or Settings:
  - 🇮🇷 فارسی (`fa`, RTL) · 🇬🇧 English (`en`) · 🇷🇺 Русский (`ru`) · 🇹🇷 Türkçe (`tr`) · 🇯🇵 日本語 (`ja`) · 🇨🇳 中文 (`zh`)
- **100% Local & Private** — Credentials are strictly **read-only**, never logged, never stored by CapWatch, and only sent to each provider's own official usage endpoint.

---

## Supported Agents

| Icon | Agent | Data Source | Label |
| :---: | :--- | :--- | :--- |
| <img src="ui/icons/antigravity.svg" width="20" height="20" alt="Antigravity" /> | **Antigravity** | Runs `agy --sandbox --print-timeout 30s --print /usage` | `Official` |
| <img src="ui/icons/claude.svg" width="20" height="20" alt="Claude Code" /> | **Claude Code** | `~/.claude/.credentials.json` → `api.anthropic.com/api/oauth/usage` | `Official` |
| <img src="ui/icons/codex.svg" width="20" height="20" alt="Codex" /> | **Codex** | `~/.codex/auth.json` → `chatgpt.com/backend-api/wham/usage` (fallback: latest `rollout-*.jsonl`) | `Official` / `Local` |
| <img src="ui/icons/opencode.svg" width="20" height="20" alt="OpenCode" /> | **OpenCode** | OpenCode session/key (SQLite DB or `auth.json`) → `opencode.ai/.../usage` | `Official` |
| <img src="ui/icons/grok.svg" width="20" height="20" alt="Grok Build" /> | **Grok Build** | `~/.grok/auth.json` (`auth.x.ai` issuer only) → `cli-chat-proxy.grok.com/v1/billing?format=credits` | `Official` |
| <img src="ui/icons/zcode.svg" width="20" height="20" alt="ZCode" /> | **ZCode** | `GLM_API_KEY` or plaintext key in `~/.zcode/v2/config.json` → `{console}/api/monitor/usage/quota/limit` | `Official` |

> **Why aren't DeepSeek Harness and AutoClaw included?**
> The official DeepSeek API uses a pay-per-token balance with concurrency limits rather than rolling 5-hour/weekly quota windows, and AutoClaw's local files only expose `zwork` wallet credit. For Z.ai GLM Coding Plan quotas, use **ZCode**.

---

## Quick Start & Build Guide

### Requirements
- **Rust** `1.77+` ([rustup.rs](https://rustup.rs))
- **Tauri CLI** (only needed for packaging installers):
  ```bash
  cargo install tauri-cli --locked
  ```

### Linux (All Distros)

Install system dependencies first:

**Debian / Ubuntu / Linux Mint / Pop!_OS**
```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev \
  build-essential pkg-config
```

**Fedora / RHEL**
```bash
sudo dnf install -y \
  webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel \
  librsvg2-devel libsoup3-devel javascriptcoregtk4.1-devel \
  openssl-devel pkg-config gcc
```

**Arch / Manjaro / EndeavourOS**
```bash
sudo pacman -S --needed \
  webkit2gtk-4.1 gtk3 libappindicator-gtk3 \
  librsvg libsoup3 pkgconf base-devel
```

> **Wayland & Desktop Notes**
> - When running under Wayland with XWayland (`DISPLAY` set), CapWatch automatically sets `GDK_BACKEND=x11` so the corner pill can pin precisely to the bottom-right corner across GNOME, KDE Plasma, Hyprland, Sway, and XFCE.
> - On GNOME, enable the **AppIndicator / KStatusNotifierItem** extension to show the tray icon.

### macOS

- Install Xcode Command Line Tools:
  ```bash
  xcode-select --install
  ```
- CapWatch uses native WKWebView, keeps the pill visible across all Spaces, and automatically clears the Dock via `monitor.work_area()`.

### Windows 10 / 11

- WebView2 is preinstalled on Windows 10/11.
- Install Visual Studio Build Tools (`Desktop development with C++`) and Rust, then build normally.
- CapWatch automatically anchors above the Windows taskbar using `monitor.work_area()`.

---

## Running & Packaging

```bash
# Run in development mode
cargo run

# Headless JSON snapshot (no GUI window opened)
cargo run -- --probe

# Debug window placement and refresh logs (never logs secrets)
CAPWATCH_DEBUG=1 cargo run

# Run unit tests
cargo test

# Build optimized release binary
cargo build --release

# Build platform installers (.deb, .rpm, .AppImage, .dmg, .msi, .exe)
cargo tauri build
```

---

## Privacy & Security

- **Zero telemetry**: no analytics, no crash reports, no third-party servers.
- **Read-only credentials**: token files are only read and never modified by CapWatch.
- **Strict CSP**: `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:;`
- **No secret logging**: even with `CAPWATCH_DEBUG=1`, credentials and tokens are never printed.

---

## Credits

- Inspired by the usage bar concept and fidelity model of [vinzdg/codenotch](https://github.com/vinzdg/codenotch) (MIT).
- Official monochrome vector agent icons sourced from [@lobehub/icons-static-svg](https://github.com/lobehub/lobe-icons).
- Licensed under the [MIT License](LICENSE).
