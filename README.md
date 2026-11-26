# Herdr Shell

Aplikasi desktop (Tauri 2) yang menjadi cangkang untuk session herdr: menampilkan dan mengelola session dalam satu jendela.

**Versi:** 0.1.0-alpha.1. Status alpha, belum stabil. Lihat [CHANGELOG.md](CHANGELOG.md).

## Install

Prasyarat: herdr >= 0.8.0. Detail lengkap di [docs/install.md](docs/install.md).

- macOS: app ditandatangani ad-hoc, tidak di-notarize. Buka app sekali, lalu System Settings > Privacy & Security > "Open Anyway" (macOS 15+), atau jalankan `xattr -dr com.apple.quarantine "/Applications/Herdr Shell.app"`.
- Windows: jika SmartScreen muncul, klik More info > Run anyway.
- Linux: `sudo apt install ./Herdr.Shell_<versi>_amd64.deb`
