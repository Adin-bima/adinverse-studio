# Changelog

Semua perubahan penting pada Herdr Shell dicatat di sini. Format mengikuti [Keep a Changelog](https://keepachangelog.com/id-ID/1.1.0/) dan proyek ini memakai [Semantic Versioning](https://semver.org/lang/id/).

## [0.2.0-alpha.1] - 2026-11-27

Pra-rilis kedua: interaksi GUI, penjelajah file, dan alat untuk agent.

### Ditambahkan
- Menu klik kanan untuk space, grup repo, tab session, tab herdr, dan pane (Shift+klik kanan tetap diteruskan ke terminal).
- Rename space, tab, dan pane langsung dari GUI; konfirmasi sebelum menutup space, stop session, atau hapus worktree.
- Command palette (`Ctrl+Shift+P` / `Cmd+Shift+P`) untuk pindah space, agent, session, dan tab, serta menjalankan aksi.
- Layout pane: preset dan layout tersimpan.
- Warna space, nama branch git per worktree yang ikut berubah tanpa polling, dan space/session favorit.
- Tukar sisi layout (sidebar di kanan) dan sidebar yang bisa dibuka/tutup.
- Penanda agent yang belum dilihat dan pintasan untuk melompat ke agent berikutnya.
- Penjelajah file read-only dengan status git, pencarian file cepat (`Ctrl+Shift+O`), dan pemantauan perubahan.
- Viewer read-only untuk kode, markdown (termasuk diagram mermaid), dan gambar; viewer bisa dipisah dua.
- Mention file ke pane agent, dan membuka path dari teks terminal.
- CLI `herdr-shell-cli`: `heavy` (menunggu slot dan memori sebelum menjalankan perintah berat), pengingat, dan antrian task.
- Server MCP untuk Claude Code (pasang dari menu tray): pengingat, notifikasi, antrian task, status memori, dan menunggu kapasitas.
- Pengingat dengan notifikasi (tunda/selesai) dan bagian "Pengingat" di sidebar.
- Status memori di status bar dan dialog "Batas tercapai" saat memori atau slot heavy tidak cukup.
- Panel "Antrian": task agent diluncurkan satu per satu sesuai batas memori, dengan jeda/lanjut, ubah batas, grafik memori, dan pemegang slot heavy.
- Hanya satu jendela aplikasi: membuka aplikasi lagi memunculkan jendela yang sudah ada.

### Keamanan
- Content Security Policy ketat pada build rilis.
- Perintah yang menerima path hanya menerima folder yang ditampilkan herdr (atau isinya).

### Keterbatasan yang diketahui
- macOS dan Windows belum diuji manual (alpha); lihat `docs/manual-checklist.md`.
- macOS: app hanya ditandatangani ad-hoc; Windows: installer belum ditandatangani.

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
