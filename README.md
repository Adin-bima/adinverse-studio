# Herdr Shell

Aplikasi desktop (Tauri 2) yang menjadi cangkang untuk session herdr: menampilkan dan mengelola session dalam satu jendela.

**Versi:** 0.1.0-alpha.1. Status alpha, belum stabil. Lihat [CHANGELOG.md](CHANGELOG.md).

## Install

Prasyarat: herdr >= 0.8.0. Detail lengkap di [docs/install.md](docs/install.md).

- macOS: app ditandatangani ad-hoc, tidak di-notarize. Buka app sekali, lalu System Settings > Privacy & Security > "Open Anyway" (macOS 15+), atau jalankan `xattr -dr com.apple.quarantine "/Applications/Herdr Shell.app"`.
- Windows: jika SmartScreen muncul, klik More info > Run anyway.
- Linux: `sudo apt install ./Herdr.Shell_<versi>_amd64.deb`

## CLI dan MCP

Satu binary konsol, `herdr-shell-cli`, ikut terpasang di samping aplikasi GUI (di Linux `/usr/bin/herdr-shell-cli`, di Windows `herdr-shell-cli.exe` di folder instalasi, di macOS di `Herdr Shell.app/Contents/MacOS/`). Di Windows binary konsol dipakai karena `herdr-shell.exe` tidak punya konsol untuk stdio.

- `herdr-shell-cli mcp`: server MCP via stdio untuk agent (pengingat, notifikasi, status memori, antrian task). Pasang dari menu tray "Pasang MCP ke Claude Code" atau lihat [docs/mcp.md](docs/mcp.md).
- `herdr-shell-cli heavy -- <perintah>`: jalankan perintah berat lewat antrean memori.
  - Slot heavy dipegang selama masih ada proses dari pohon perintah itu. Linux/macOS: proses turunan mewarisi kunci slot, jadi slot baru lepas setelah proses terakhir yang memegangnya selesai, juga bila CLI di-kill. Akibatnya daemon yang ditinggal perintah (mis. server build) tetap memegang slot sampai daemon itu berhenti; daemon yang menutup semua file descriptor-nya melepas slot lebih awal. Linux juga menghentikan anak langsung (SIGTERM) bila CLI mati; cucu tidak dihentikan, tapi tetap terhitung lewat kunci slot.
  - Windows: perintah berjalan di job object yang dimatikan saat CLI berakhir, jadi seluruh pohon proses (termasuk daemon yang ditinggal) ikut berhenti ketika perintah selesai atau CLI di-kill. Proses yang sempat dibuat anak sebelum masuk job (jeda sangat singkat setelah start) tidak ikut terhitung.
- Windows: jalankan CLI dengan hak yang sama dengan app (keduanya biasa atau keduanya elevated). Kombinasi berbeda belum diverifikasi, lihat [docs/manual-checklist.md](docs/manual-checklist.md).

Saat build, `scripts/prepare-cli.mjs` (dipanggil `beforeBuildCommand`) membangun CLI dan menyalinnya ke `src-tauri/binaries/herdr-shell-cli-<target-triple>` untuk `bundle.externalBin`.
