# Kadraj — Local Control & Virtual Camera for TP-Link Tapo C211

**Kadraj** is a lightweight Windows x64 desktop application for controlling TP-Link Tapo C211 IP cameras entirely over your local network (RTSP + ONVIF), with smooth AI/hardware auto-tracking, OBS Virtual Camera output for Discord/Zoom/Meet/Teams, and OBS-style live text & image overlays.

> Runs 100% locally with no cloud dependency. You can optionally block the camera's internet (WAN) access on your router via its MAC address and keep using it strictly over LAN.

---

## Download

Grab the ready-to-run packages from the [**Releases**](https://github.com/mooncu2/Kadraj/releases) page:

| Package | Description |
|---|---|
| `Kadraj-1.0.0-Windows-x64-Tam.zip` | **Recommended (Full Portable Bundle)** — Includes `Kadraj.exe`, AI models, `onnxruntime.dll`, and bundled `ffmpeg.exe`. Extract and run immediately. |
| `Kadraj-1.0.0-Windows-x64-Hafif.zip` | **Lite Bundle** — Smaller download if you already have `ffmpeg` installed on your system `PATH`. |
| `Kadraj-1.0.0-x64.msix` | **Microsoft Store / MSIX Package** — Native Windows 10/11 packaged format. |

---

## Key Features

- **5-Step First-Run Onboarding Wizard:** Walks end users through unboxing and connecting Tapo C211 to Wi-Fi, creating a local camera account & enabling Third-Party Compatibility, setting a Static IP in Tapo Device Settings, optionally blocking WAN access by MAC address for LAN-only privacy, and verifying the OBS Virtual Camera driver.
- **Smooth & Quiet Auto-Tracking:**
  - **Camera Hardware Tracking (0% CPU):** Directly toggles Tapo C211's built-in on-chip tracking with zero PC CPU usage.
  - **Person Tracking (YOLOX-Nano):** Low-CPU local AI person tracking with calibrated quiet motor gears to eliminate pan/tilt stepper whine.
  - **Face Tracking (UltraFace):** Low-latency local face tracking.
- **OBS Virtual Camera Output:** One-click 1280×720 NV12 virtual webcam feed ready for Discord, Zoom, Google Meet, Microsoft Teams, and browsers.
- **OBS-Style Live Overlays (Text & Photo/Logo):**
  - Add as many texts and photos as you like. Each one has its own position, size, opacity, and on/off switch.
  - Mirror any of them horizontally or vertically with a checkbox, or by pulling a corner past the opposite side.
  - Click, drag-to-move (with magnetic center snapping), and resize from all 4 corners directly on the live preview.
  - Zero-lag live opacity adjustment reflected across preview, virtual camera, snapshots, and video recordings.
- **Smooth Digital Zoom & Presets:** 1×–10× smooth zoom with motion-compensated framing, saved pan/tilt presets, startup & standby positions, and automatic camera power-on/power-off on launch/exit.
- **Flexible Preview & Global Hotkeys:** One-click preview toggle, direct `− / 100% / +` preview sizing, system tray background mode, and customizable system-wide keyboard shortcuts.
- **Local Credential Security:** Camera and optional TP-Link credentials are encrypted locally using Windows DPAPI (`hesap.dat`), readable only by your Windows account.

---

## Quick Start

1. Extract the **Full Portable Bundle** (`Kadraj-1.0.0-Windows-x64-Tam.zip`) and launch `Kadraj.exe`.
2. Follow the **5-step setup wizard**:
   - Connect Tapo C211 to your 2.4 GHz Wi-Fi network in the Tapo mobile app.
   - Create a local **Camera Account** and enable **Third-Party Compatibility**.
   - Enable **Static IP** under **Device Settings > Advanced Settings > Network Settings** and note the IP address.
   - *(Optional)* Block the camera's MAC address from WAN (internet) in your router while keeping LAN access open.
   - Install [OBS Studio](https://obsproject.com/) if you plan to use Virtual Camera output.
3. Enter your camera's Static IP and local account credentials, then click **Connect**.

For detailed documentation in Turkish, see [**KULLANIM.md**](KULLANIM.md).

---

## Building & Packaging from Source (Windows x64)

### Prerequisites
- [Rust](https://www.rust-lang.org/) (`x86_64` Windows toolchain)
- [FFmpeg](https://ffmpeg.org/) (`ffmpeg.exe` in `PATH` or next to `Kadraj.exe`)
- *(Optional, for MSIX packaging)* Windows 10/11 SDK (`makeappx.exe`, `signtool.exe`)

### Build & Test

```powershell
cargo build --release --locked
cargo test --release --locked
```

Copy `target\release\kadraj.exe` as `Kadraj.exe` alongside `onnxruntime.dll`, `face.onnx`, and `person.onnx`.

### Build Release & MSIX Packages

```powershell
powershell -ExecutionPolicy Bypass -File .\paketle.ps1
```

This generates the Full ZIP, Lite ZIP, Microsoft Store MSIX package, and `SHA256SUMS.txt` inside `Yayin\`.

---

## Third-Party Components & Licenses

- Camera control protocol adapted from [pytapo](https://github.com/JurajNyiri/pytapo) and [tapo-v4-protocol](https://github.com/freeKC/tapo-v4-protocol) (MIT).
- **YOLOX-Nano** (`person.onnx`, Apache-2.0 — see `person-license.txt`)
- **UltraFace RFB-320** (`face.onnx`, MIT — see `face-license.txt`)
- **ONNX Runtime** (`onnxruntime.dll`, MIT — see `ort-license.txt`)
- [OBS Studio](https://obsproject.com/) & [FFmpeg](https://ffmpeg.org/)
