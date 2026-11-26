# Changelog

Semua perubahan penting pada Herdr Shell dicatat di sini. Format mengikuti [Keep a Changelog](https://keepachangelog.com/id-ID/1.1.0/) dan proyek ini memakai [Semantic Versioning](https://semver.org/lang/id/).

## [0.1.0-alpha.1] - 2026-11-27

Rilis pra-rilis pertama (Plan 1).

### Ditambahkan
- Tab session: buka session yang sudah ada atau buat baru; menutup tab hanya melepas (detach) session.
- Client herdr asli berjalan di terminal, dengan sidebar dan tab bar TUI di-crop agar tidak dobel dengan UI aplikasi.
- Sidebar space dikelompokkan per repo worktree, dengan buka/tutup grup, pencarian, dan status agent.
- Penanda agent "butuh kamu" dan "sedang jalan".
- Tab herdr per space.
- Notifikasi desktop.
- Tray: tutup ke tray dan jalankan saat login.
- Dukungan Linux, macOS, dan Windows.

### Belum ada
- File explorer, command palette (Plan 2/3).
- Pengingat dan MCP, antrian dan memory watcher (Plan 2/3).
- Multi-window, drag & drop (Plan 2/3).
- Klik kanan pada pane, rename lewat GUI (Plan 2/3).

### Keterbatasan yang diketahui
- macOS: app hanya ditandatangani ad-hoc; buka lewat "Open Anyway" di System Settings > Privacy & Security.
- Windows: installer belum ditandatangani; SmartScreen bisa muncul.
- macOS/Windows belum diuji manual (alpha).
- Paket .deb alpha: hapus dulu sebelum memasang versi final.
