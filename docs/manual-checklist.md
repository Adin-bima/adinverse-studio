# Checklist manual per OS

Dijalankan dengan `pnpm tauri dev` kecuali dinyatakan lain. Centang per OS setelah lolos.

## Task 10: session tab dan terminal

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Panel "+ Session" muncul pertama kali | [ ] | [ ] | [ ] |
| Buka `work-23-nov`: hanya area pane TUI terlihat (sidebar dan tab bar herdr ter-crop), bisa diketik, klik mouse mengenai pane yang benar | [ ] | [ ] | [ ] |
| Di terminal biasa, TUI yang sama tetap punya sidebar | [ ] | [ ] | [ ] |
| `Ctrl+Shift+T` membuka panel | [ ] | [ ] | [ ] |
| `Ctrl+Shift+W` menutup tab, `herdr session list` tetap `running` | [ ] | [ ] | [ ] |
| Buat `hs-manual-test` di folder sementara: tab baru muncul | [ ] | [ ] | [ ] |
| Restart app: tab yang sama terbuka lagi | [ ] | [ ] | [ ] |

## Task 11: sidebar dan bar tab herdr

Dilakukan di `work-23-nov`.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Grup `repo-a` berisi 40 worktree atau lebih | [ ] | [ ] | [ ] |
| Buka/tutup grup lewat header, keadaan diingat setelah restart | [ ] | [ ] | [ ] |
| Cari "1" menyisakan worktree TASK-1 | [ ] | [ ] | [ ] |
| Pindah space di TUI terminal biasa: sorotan sidebar GUI ikut | [ ] | [ ] | [ ] |
| Deskripsi panjang wrap tanpa `…` buatan GUI | [ ] | [ ] | [ ] |

## Task 12: tray, tutup ke tray, performa, alur penuh

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Tutup window: app tetap di tray | [ ] | [ ] | [ ] |
| Agent pindah ke `blocked`: notifikasi "Agent butuh kamu" muncul, klik membuka window di space/pane itu | [ ] | [ ] | [ ] |
| `yes \| head -c 200000000` di tab session tidak aktif: pindah tab, ketik di tab lain, buka/tutup grup sidebar tanpa jeda lebih dari 200 ms | [ ] | [ ] | [ ] |
| Memori dengan 3 session terbuka dicatat di `docs/spikes/2026-11-26-p1-spikes.md` bagian "Performa" | [ ] | [ ] | [ ] |
| "Keluar" dari tray: `herdr session list` menunjukkan session tetap `running` | [ ] | [ ] | [ ] |
| Session di-stop dari terminal saat terbuka di GUI: tab abu-abu + "Start dan attach"; start kembali normal | [ ] | [ ] | [ ] |
| "Jalankan saat login" (autostart) bisa dinyalakan dan dimatikan dari menu tray | [ ] | [ ] | [ ] |

## Test live

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| `cargo test --manifest-path src-tauri/Cargo.toml -- --ignored` (butuh herdr terpasang) | [ ] | [ ] | [ ] |
