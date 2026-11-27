# Adinverse Studio

Adinverse Studio adalah GUI di atas [herdr](https://herdr.dev). Session, pane, dan agent dijalankan oleh herdr.

Aplikasi desktop (Tauri 2) yang menjadi cangkang untuk session herdr: menampilkan dan mengelola session dalam satu jendela.

**Versi:** 0.1.0-alpha.1. Status alpha, belum stabil. Lihat [CHANGELOG.md](CHANGELOG.md).

## Install

herdr (>= 0.8.0) dideteksi otomatis. Kalau belum ada, Adinverse Studio memasangnya saat pertama dibuka lewat installer resmi herdr.dev (butuh internet). Detail lengkap di [docs/install.md](docs/install.md).

- macOS: app ditandatangani ad-hoc, tidak di-notarize. Buka app sekali, lalu System Settings > Privacy & Security > "Open Anyway" (macOS 15+), atau jalankan `xattr -dr com.apple.quarantine "/Applications/Adinverse Studio.app"`.
- Windows: jika SmartScreen muncul, klik More info > Run anyway.
- Linux: `sudo apt install ./Adinverse.Studio_<versi>_amd64.deb`

## Troubleshooting (Linux)

Layar kosong, berkedip, atau jendela tidak menggambar di beberapa GPU/driver adalah masalah WebKitGTK. Pilih **Mode render** di Pengaturan (ikon gigi di bar tab, palette "Buka pengaturan", atau menu tray "Mode render (Linux)"), lalu mulai ulang Adinverse Studio (session dan agent tetap berjalan):

| Mode | Variabel lingkungan |
| --- | --- |
| Bawaan | (tidak ada) |
| Matikan DMA-BUF | `WEBKIT_DISABLE_DMABUF_RENDERER=1` |
| Render CPU | `WEBKIT_SKIA_ENABLE_CPU_RENDERING=1` |
| Matikan compositing | `WEBKIT_DISABLE_COMPOSITING_MODE=1` |

Pilihan disimpan di `state.json` (`renderMode`) dan dipasang saat start. Variabel yang sudah kamu set sendiri di lingkungan tidak pernah ditimpa, jadi bisa juga dijalankan manual: `WEBKIT_DISABLE_DMABUF_RENDERER=1 adinverse-studio`. Mode ini diabaikan di macOS dan Windows.

Mengetik terasa tertunda? Di Linux terminal memakai renderer DOM secara default karena WebGL di WebKitGTK menunda frame. Ubah lewat **Renderer terminal** di Pengaturan (Otomatis, WebGL, atau DOM); berlaku langsung tanpa mulai ulang. Pilihan disimpan di `state.json` (`terminalRenderer`).

## CLI dan MCP

Satu binary konsol, `adinverse-studio-cli`, ikut terpasang di samping aplikasi GUI (di Linux `/usr/bin/adinverse-studio-cli`, di Windows `adinverse-studio-cli.exe` di folder instalasi, di macOS di `Adinverse Studio.app/Contents/MacOS/`). Di Windows binary konsol dipakai karena `adinverse-studio.exe` tidak punya konsol untuk stdio.

- `adinverse-studio-cli mcp`: server MCP via stdio untuk agent (pengingat, notifikasi, status memori, antrian task). Pasang dari menu tray "Pasang MCP…" (pilih agent yang dideteksi) atau lihat [docs/mcp.md](docs/mcp.md).
- `adinverse-studio-cli heavy -- <perintah>`: jalankan perintah berat lewat antrean memori.
  - Slot heavy dipegang selama masih ada proses dari pohon perintah itu. Linux/macOS: proses turunan mewarisi kunci slot, jadi slot baru lepas setelah proses terakhir yang memegangnya selesai, juga bila CLI di-kill. Akibatnya daemon yang ditinggal perintah (mis. server build) tetap memegang slot sampai daemon itu berhenti; daemon yang menutup semua file descriptor-nya melepas slot lebih awal. Linux juga menghentikan anak langsung (SIGTERM) bila CLI mati; cucu tidak dihentikan, tapi tetap terhitung lewat kunci slot.
  - Windows: perintah berjalan di job object yang dimatikan saat CLI berakhir, jadi seluruh pohon proses (termasuk daemon yang ditinggal) ikut berhenti ketika perintah selesai atau CLI di-kill. Proses yang sempat dibuat anak sebelum masuk job (jeda sangat singkat setelah start) tidak ikut terhitung.
- Windows: jalankan CLI dengan hak yang sama dengan app (keduanya biasa atau keduanya elevated). Kombinasi berbeda belum diverifikasi, lihat [docs/manual-checklist.md](docs/manual-checklist.md).

Saat build, `scripts/prepare-cli.mjs` (dipanggil `beforeBuildCommand`) membangun CLI dan menyalinnya ke `src-tauri/binaries/adinverse-studio-cli-<target-triple>` untuk `bundle.externalBin`.

## Zoom

`Ctrl`/`Cmd` + `=`, `-`, `0` (atau roda mouse) mengatur zoom jendela; di dalam penampil file hanya zoom penampil. Kombinasi ini diambil GUI, TUI tidak menerimanya.
