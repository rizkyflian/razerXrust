# razerrust

**Lightweight, native Windows mouse settings for Razer mice — written in pure Rust & Win32/GDI.**

No account, no Electron runtime, no background services, and no telemetry. One standalone executable (~1.1 MB) for the system tray, native settings window, and CLI.

![razerrust Customize window](docs/preview.png)

---

## Why razerrust? (vs. Razer Synapse 4)

| Metric | Razer Synapse 4 | razerrust |
|---|---|---|
| **Processes** | 11 × `RazerAppEngine.exe` (Electron) + `razer_elevation_service` + `Razer Game Manager Service 3` | **1 × `razerrust.exe`** (tray + UI on demand) |
| **Memory (Working Set)** | **~1.5 GB** total (largest single process ~260 MB) | **~16 MB** with Settings open (~3.6 MB private commit) |
| **Disk Footprint** | **220 MB+** Electron runtime + per-device modules | **~1.1 MB** single executable, zero external DLLs |
| **Background Services** | Required (continuous renderer polling & game manager) | **None** — runs only as a lightweight tray app / CLI |
| **Account & Telemetry** | Required / cloud-connected | **None** — 100% local TOML configuration |

*Synapse 4 figures are measured on Windows against the stock installation; razerrust figures are measured with the Settings window open.*

---

## Features

- **Performance & Sensor**
  - Up to 5 onboard DPI stages with independent X/Y sensitivity (from 100 DPI up to your mouse's sensor limit).
  - Polling rate switching from **125 Hz up to 8000 Hz** (classic and HyperPolling).
  - **Dynamic Sensitivity** (acceleration presets *Classic*, *Natural*, *Jump*, and editable *Custom* monotone spline curves).
  - **Sensor Rotation** (-30° to +30°) and Focus Pro **Smart Tracking** / **Asymmetric Cut-off** calibration.
- **Customize & Macros**
  - Remap buttons across both **Normal** and **Hypershift** layers (mouse clicks, keyboard chords, media keys, DPI actions, double-click, turbo, profile switching, and power/sleep keys).
  - Record and store **onboard macros** on mice with macro memory, or play **software macros** (`launch:` program/URL, `text:` Unicode typing, key sequences) via the tray hook on mice without macro memory.
- **Automatic Per-Game Profiles**
  - Scans locally installed games from **Steam, Epic Games, GOG Galaxy, Xbox app, EA app, Battle.net, Riot, Ubisoft Connect, and Rockstar** (plus any manually added `.exe`).
  - Automatically switches DPI stage, polling rate, and button layout when a game takes the foreground, then restores your base profile when you exit.
- **Power, Lighting & Wireless Dongle**
  - Live battery percentage in the system tray icon, desktop low-battery alert, idle sleep timer, and low-power mode threshold.
  - Zone lighting controls (Off, Static, Breathing, Spectrum, and brightness) on supported mice.
  - HyperPolling dongle pairing, unpairing, and indicator LED mode.
- **Native UI, Tray & Full CLI**
  - Hardware-accelerated-feel dark Win32/GDI interface with per-monitor DPI awareness.
  - Live controls on **Performance**; draft/Save/Cancel workflow on **Customize** so accidental edits never hit your mouse prematurely.
  - Full command-line interface for scripting, diagnostics, and raw HID probing.

![razerrust Performance window](docs/performance.png)

---

## Installation & Quick Start

1. Download `razerrust.exe` from the [Releases](https://github.com/rizkyflian/razerXrust/releases) page (or build from source below).
2. Close any other Razer mouse configuration tray utility before launching so HID writes do not collide.
3. Run `razerrust.exe` to open **Settings** (or `razerrust.exe --tray` to start minimized in the system tray).

### Configuration & Portable Mode

- **Standard mode**: Configurations are stored in `%APPDATA%\razerrust\` (`config.toml`, or model-specific files such as `config-basilisk-v2.toml`).
- **Portable mode**: Place a `config.toml` file beside `razerrust.exe` to keep all settings and logs in the same directory.
- **Read-only safety**: Verified models allow direct onboard writes. Unverified or unlisted Razer mice open in **read-only** mode by default until you explicitly enable writes on the **Devices** tab.

---

## CLI Usage

```powershell
razerrust status                       # Battery, DPI, polling rate, sleep, sensor, dongle
razerrust probe [--serials]            # Dump raw HID capabilities (serials masked by default)
razerrust apply                        # Push config file changes to onboard memory
razerrust import                       # Save current onboard mouse settings to config
razerrust dpi <x> [y]                  # Set live DPI
razerrust stages <active> <dpi>...     # Configure up to 5 DPI stages
razerrust polling <hz>                 # 125 | 250 | 500 | 1000 | 2000 | 4000 | 8000
razerrust autostart on|off             # Toggle tray startup at Windows login
razerrust ui                           # Open the Settings window
razerrust --help                       # List all commands (lighting, macros, pairing, sensor, etc.)
```

*(Wireless mice only respond while awake — move the mouse when running CLI commands.)*

---

## Build from Source

Requires Windows and a stable Rust toolchain:

```powershell
cargo test --locked
cargo build --release --locked
.\target\release\razerrust.exe status
```

### GitHub Integration & Updates

`repository` in `Cargo.toml` enables the **GitHub** link on the **About** section, crash report issue links, and the daily check for new GitHub Releases (one `GET` request to `api.github.com`, disableable via `[tray] check_updates = false`).

---

## Documentation, Attribution & License

- **Supported hardware & HID protocol reference**: [`docs/protocol-reference.md`](docs/protocol-reference.md)
- **Trademarks & third-party notices**: [`docs/upstream-notices.md`](docs/upstream-notices.md)
- **Crate dependency licenses**: [`docs/dependency-licenses.txt`](docs/dependency-licenses.txt)
- **License**: MIT — see [`LICENSE`](LICENSE) (Copyright © 2026 Rizky Filian).
