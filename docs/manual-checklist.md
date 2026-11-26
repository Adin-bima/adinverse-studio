# Checklist manual per OS

Dijalankan dengan `pnpm tauri dev` kecuali dinyatakan lain. Centang per OS setelah lolos.

## Session tab dan terminal

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Panel "+ Session" muncul pertama kali | [ ] | [ ] | [ ] |
| Buka `hs-large`: hanya area pane TUI terlihat (sidebar dan tab bar herdr ter-crop), bisa diketik, klik mouse mengenai pane yang benar | [ ] | [ ] | [ ] |
| Di terminal biasa, TUI yang sama tetap punya sidebar | [ ] | [ ] | [ ] |
| `Ctrl+Shift+T` membuka panel | [ ] | [ ] | [ ] |
| `Ctrl+Shift+W` menutup tab, `herdr session list` tetap `running` | [ ] | [ ] | [ ] |
| Buat `hs-manual-test` di folder sementara: tab baru muncul | [ ] | [ ] | [ ] |
| Restart app: tab yang sama terbuka lagi | [ ] | [ ] | [ ] |

## Sidebar dan bar tab herdr

Dilakukan di `hs-large`.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Grup `repo-a` berisi 40 worktree atau lebih | [ ] | [ ] | [ ] |
| Buka/tutup grup lewat header, keadaan diingat setelah restart | [ ] | [ ] | [ ] |
| Cari "1" menyisakan worktree TASK-1 | [ ] | [ ] | [ ] |
| Pindah space di TUI terminal biasa: sorotan sidebar GUI ikut | [ ] | [ ] | [ ] |
| Deskripsi panjang wrap tanpa `…` buatan GUI | [ ] | [ ] | [ ] |

## Tray, tutup ke tray, performa, alur penuh

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Tutup window: app tetap di tray | [ ] | [ ] | [ ] |
| Agent pindah ke `blocked`: notifikasi "Agent butuh kamu" muncul, klik membuka window di space/pane itu | [ ] | [ ] | [ ] |
| `yes \| head -c 200000000` di tab session tidak aktif: pindah tab, ketik di tab lain, buka/tutup grup sidebar tanpa jeda lebih dari 200 ms | [ ] | [ ] | [ ] |
| Memori dengan 3 session terbuka dicatat di `docs/spikes/2026-11-26-p1-spikes.md` bagian "Performa" | [ ] | [ ] | [ ] |
| "Keluar" dari tray: `herdr session list` menunjukkan session tetap `running` | [ ] | [ ] | [ ] |
| Session di-stop dari terminal saat terbuka di GUI: tab abu-abu + "Start dan attach"; start kembali normal | [ ] | [ ] | [ ] |
| "Jalankan saat login" (autostart) bisa dinyalakan dan dimatikan dari menu tray | [ ] | [ ] | [ ] |

## Penjelajah file dan viewer read-only

Dengan penjelajah terbuka. Gunakan session uji sementara, jangan session yang sedang dipakai kerja.

### Penjelajah file

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| `Ctrl+Shift+E` (`Cmd+Shift+E` di macOS) dan ikon tab bar membuka/menutup panel di tepi kanan; terminal menyempit dan refit; lebar bertahan setelah restart | belum | belum | belum |
| Header `repo · /…/repo` satu baris dengan ellipsis tengah, path penuh saat hover; klik menyalin path (toast "Path disalin") | belum | belum | belum |
| `node_modules` dan file yang di-ignore git tersembunyi; tombol mata menampilkannya redup; pilihan bertahan setelah restart | belum | belum | belum |
| Edit file terlacak dari terminal: tanda `M` kuning pada file dan folder induk dalam sekitar 1 detik; file baru `U`; `git add` jadi `A` | belum | belum | belum |
| Pindah space atau session: root berganti; kembali ke space semula, folder yang terbuka tetap terbuka | belum | belum | belum |
| Navigasi keyboard pohon (↑ ↓ → ← Home End Enter); pembaca layar menyebut item, level, status buka, dan tanda | belum | belum | belum |
| `Ctrl+Shift+O`: pencarian file, ↑/↓/Enter membuka file, Esc menutup; repo lebih dari 50 ribu file menampilkan catatan terpotong | belum | belum | belum |
| Space non-worktree: root mengikuti cwd pane/agent fokus; `cd` di pane memindahkan root | belum | belum | belum |
| Jendela sempit dengan pohon dan viewer terbuka: terminal minimal 200 px | belum | belum | belum |
| Ganti space dengan keyboard saat pencarian terbuka, lalu pilih file: pencarian ter-reset ke root baru | belum | belum | belum |

### Layout cermin dengan penjelajah

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Dengan penjelajah terbuka urutan dari kiri ke kanan: `pohon · viewer · terminal · sidebar` | belum | belum | belum |
| Mode cermin: sidebar, terminal, viewer, dan pohon bertukar sisi tanpa pane yang terpotong atau tumpang tindih; terminal tetap bisa diketik dan klik mouse mengenai pane yang benar | belum | belum | belum |

### Viewer kode

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| File 20 ribu baris dibuka tanpa jeda terasa dan bisa di-scroll mulus | belum | belum | belum |
| `Ctrl+F` mencari di dalam file; editor read-only tetapi bisa difokus dengan Tab dan menyeleksi teks | belum | belum | belum |
| Ubah file dari terminal: viewer memuat ulang, posisi scroll tetap, tanpa kedip | belum | belum | belum |
| Baris yang diseleksi tampil di footer "Baris a-b"; CRLF tampil sama dengan LF | belum | belum | belum |
| Bahasa lain (Python, SQL, TOML, dll.) dimuat saat pertama dibuka, tanpa jeda lama | belum | belum | belum |

### Viewer markdown

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Toggle Render/Sumber menjaga posisi scroll | belum | belum | belum |
| Heading, tabel, daftar tugas (tidak bisa dicentang), blok kode berwarna | belum | belum | belum |
| Blok ```mermaid ter-render; diagram tidak valid menampilkan "Diagram tidak valid" tanpa merusak halaman | belum | belum | belum |
| Gambar lokal tampil; gambar eksternal tidak dimuat | belum | belum | belum |
| Link `#anchor` men-scroll ke heading; link ke file lain membuka tab di group yang sama; link `file.md#heading` men-scroll setelah terbuka | belum | belum | belum |
| Link http/https/mailto membuka browser; skema lain tidak melakukan apa pun | belum | belum | belum |
| HTML mentah di dalam markdown tampil sebagai teks, tidak dieksekusi (sanitasi) | belum | belum | belum |

### Gambar, biner, dan split viewer

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Gambar: Fit/100%, label "PNG · lebar x tinggi · ukuran"; file rusak menampilkan "Gambar tidak bisa ditampilkan" | belum | belum | belum |
| File biner menampilkan ukuran dan tombol "Buka dengan aplikasi lain" | belum | belum | belum |
| Seret tab ke tepi kanan/kiri membuka group kedua; Esc membatalkan seret; separator bisa digeser dengan mouse dan keyboard | belum | belum | belum |
| Menu tab: ganti orientasi split; layout split dan rasio bertahan setelah restart | belum | belum | belum |

### Mention ke pane

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| `Alt+K` di viewer dan di pohon (file dan folder) membuka popover mention; teks seleksi masuk bila "sertakan" aktif; tanpa seleksi berarti seluruh file | belum | belum | belum |
| Kirim hanya menyisipkan teks (tanpa Enter); Enter hanya lewat tombol Enter/Kirim di popover; `Alt+Enter` menyisipkan lalu fokus ke pane | belum | belum | belum |
| Isi lebih dari 64 KB: hanya ref dan detail terkirim, toast "Isi terlalu besar untuk dikirim (maks 64 KB)" | belum | belum | belum |
| Nama file dengan spasi, kutip, `$(...)`, backtick, `;`, atau karakter kontrol: dikutip dengan benar atau ditolak dengan toast; tidak pernah dieksekusi | belum | belum | belum |
| Teks multibaris dikirim sebagai bracketed paste dan tidak langsung dieksekusi di shell | belum | belum | belum |
| Pane yang sudah ditutup: toast fallback, tidak ada teks nyasar ke pane lain | belum | belum | belum |
| Popover: Esc menutup, Tab terjebak di dalam, `Ctrl+Tab` mengganti target, tidak menutup saat jendela kehilangan fokus | belum | belum | belum |

### Buka dari terminal dan aplikasi lain (keamanan)

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Path di keluaran terminal (`src/a.ts:12:3`) menjadi link hanya saat `Ctrl` (`Cmd` di macOS) ditahan; Ctrl+klik membuka file di viewer pada baris itu | belum | belum | belum |
| Ctrl+klik tidak pernah meluncurkan program: tidak ada proses baru, hanya viewer yang terbuka | belum | belum | belum |
| Path di luar root space atau `~/...` tidak menjadi link yang bisa dibuka | belum | belum | belum |
| "Buka di editor" memakai `$VISUAL`/`$EDITOR` GUI; tanpa editor GUI muncul toast "Tidak ada editor GUI…" dan tidak jatuh ke aplikasi default | belum | belum | belum |
| "Buka dengan aplikasi lain" menolak tipe di luar allowlist (`.sh`, `.exe`, `.reg`, `.desktop`, `.svg`, `.zip`, tanpa ekstensi, folder, file dengan bit eksekusi atau `#!`) dengan toast dan aksi "Tampilkan di file manager" | belum | belum | belum |
| "Buka dengan aplikasi lain" tetap berhasil untuk tipe allowlist (pdf, docx, png, mp4, dll.) | belum | belum | belum |
| Symlink `catatan.txt` yang menunjuk ke `.reg` ditolak; ekstensi huruf besar dan karakter Unicode serupa (mis. tanda Kelvin pada `.mkv`) tidak lolos | belum | belum | belum |
| "Tampilkan di file manager" membuka file manager dengan file terpilih | belum | belum | belum |
| Nama file bertanda kontrol atau metakarakter shell tidak pernah diinterpretasi oleh shell | belum | belum | belum |

## Agent, pengingat, MCP, memori, gate, antrian

Semua belum dijalankan. Butuh GUI dan session herdr sungguhan.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Tray "Pasang MCP ke Claude Code": entri `herdr-shell` muncul di `claude mcp list` | belum | belum | belum |
| Claude Code memanggil `remind` lalu `notify` lewat MCP: pengingat tercatat, notifikasi muncul | belum | belum | belum |
| Pengingat jatuh tempo: notifikasi punya aksi tunda dan selesai, klik membuka pane agent asal | belum | belum | belum |
| Tunda pengingat dari notifikasi: muncul lagi sesuai durasi tunda; "selesai" menghapusnya | belum | belum | belum |
| Dialog batas: override satu penunggu saja, penunggu lain tetap menunggu | belum | belum | belum |
| Dialog batas: naikkan batas, penunggu yang muat langsung jalan | belum | belum | belum |
| Dialog batas: tahan (hold), tidak ada yang jalan sampai dilepas | belum | belum | belum |
| Status bar memori: level dan angka berubah mengikuti pemakaian, grafik riwayat bergerak | belum | belum | belum |
| Panel antrian: task dari `queue_task` muncul, berpindah antre, meluncur, jalan, selesai | belum | belum | belum |
| Panel antrian: batal task antre dan task jalan | belum | belum | belum |
| Panel antrian: agent belum siap saat ditutup memunculkan "Agent belum siap — tutup space?" dengan pilihan jelas | belum | belum | belum |
| Gate lokal: `herdr-shell-cli heavy -- sleep 600` terlihat memegang slot di status bar; `kill -9` CLI melepas slot | belum | belum | belum |
| Windows: `herdr-shell-cli heavy -- cmd /c "start /b ping -t localhost"` lalu tutup/kill CLI: seluruh pohon proses (termasuk proses latar) berhenti (job object kill-on-close, CLI masuk job sebelum spawn) | n/a | n/a | belum |
| Linux: lebih dari 4 notifikasi bertombol sekaligus (pengingat, batas): yang ke-5 dst. tampil tanpa tombol; notifikasi yang tak disentuh tertutup sendiri setelah 10 menit dan thread tunggunya selesai | belum | n/a | n/a |
| Slot dipegang daemon: `heavy -- sh -c "sleep 600 &"` selesai tapi slot tetap terpakai; CLI lain yang menunggu dan panel Antrian menampilkan "dipegang: … (pid N), proses induk sudah selesai" | belum | belum | belum |
| Menunggu slot heavy ≥ 2 menit memunculkan dialog "Batas tercapai"; "Lanjut sekali ini" menjalankan perintah itu saja dengan nomor slot di atas batas | belum | belum | belum |
| Batalkan task berstatus tidak dikenal (file dari versi lebih baru): pesan "status tugas tidak dikenal (versi lebih baru?) — tidak bisa dibatalkan di versi ini" | belum | belum | belum |
| Windows: CLI non-elevated dengan app elevated (dan sebaliknya): catat perilaku (socket tersambung atau tidak, fallback file data, pesan error) | n/a | n/a | belum |
| Paket terpasang berisi `herdr-shell-cli` di samping app (deb, dmg, nsis/msi) | belum | belum | belum |
| Sidebar berurutan: Favorit, daftar space, "Agent butuh kamu", "Sedang jalan", Pengingat, lalu tombol Antrian; sama saat layout dicerminkan | belum | belum | belum |
| Palet: "Buat pengingat…" membuka sidebar dengan form pengingat; "Buka antrian", "Tambahkan ke antrian…" (space aktif), "Jeda antrian"/"Lanjutkan antrian" berjalan | belum | belum | belum |
| Menu space "Tambahkan ke antrian…": form terisi session dan folder space itu; nonaktif untuk space tanpa folder | belum | belum | belum |
| Folder task dari window yang bukan folder space herdr ditolak | belum | belum | belum |

Dicek tanpa GUI (Linux, 2026-11-27): `herdr-shell-cli heavy -- sleep 600` memegang `heavy.slot1.lock`; setelah `kill -9` pada CLI, lock bebas dan `heavy -- true` langsung jalan, proses `sleep` ikut hilang (PDEATHSIG). Paket `.deb` debug berisi `usr/bin/herdr-shell-cli`.

## Test live

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| `cargo test --manifest-path src-tauri/Cargo.toml -- --ignored` (butuh herdr terpasang) | [ ] | [ ] | [ ] |

## Interaksi (menu, rename, agent, layout, palet, warna, mirror)

Belum dijalankan di GUI manapun. Pakai session uji sekali pakai (aksi merusak) dan jangan sentuh session kerja sungguhan. Isi "ok" atau catatan per OS; "belum" = belum diuji.

### Menu space, tab, session, dan rename

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Rename space lewat F2, double-click, dan menu; kosongkan field + Enter mengembalikan nama otomatis | belum | belum | belum |
| Rename worktree: label baru tampil, folder tampil di baris kecil; label default herdr untuk worktree baru sama dengan nama folder | belum | belum | belum |
| Stop socket lalu rename: nama lama kembali dan toast muncul | belum | belum | belum |
| Hapus worktree dengan file belum di-commit: peringatan muncul; tanpa centang tidak ada yang hilang | belum | belum | belum |
| Stop session dari menu tab session: `herdr session list` menunjukkan `stopped` | belum | belum | belum |
| Semua menu penuh lewat keyboard: Shift+F10 / tombol Menu, panah, Kanan/Kiri di submenu Warna, Enter, Esc mengembalikan fokus | belum | belum | belum |
| Submenu membalik ke kiri dekat tepi kanan window | belum | belum | belum |
| Tutup space / tab dengan agent working meminta konfirmasi; tanpa agent langsung tutup | belum | belum | belum |
| "Salin path" menampilkan toast; "Buka folder" membuka file manager; "Worktree baru..." pada grup membuka form repo itu | belum | belum | belum |

### Menu pane dan klik kanan

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Klik kanan tiap pane (3 pane): pane itu fokus, menu GUI terbuka, menu TUI herdr tidak | belum | belum | belum |
| Klik kanan pada border atau chrome: tidak terjadi apa-apa | belum | belum | belum |
| Shift+klik kanan di program berbasis mouse (vim `:set mouse=a`, htop, mc): program menerima klik, menu GUI tidak terbuka | belum | belum | belum |
| Shift+klik kanan di prompt shell biasa (zsh/bash), `cat`, `less`, `ssh`: tidak ada teks escape nyasar | belum | belum | belum |
| Aksi menu: split kanan/bawah, zoom, rename pane (kosong = nama otomatis), pindah ke tab / tab baru / space baru, salin layar, tempel (bracketed paste di vim), tutup (agent working meminta konfirmasi) | belum | belum | belum |
| Label pane hasil rename tampil (cek apakah `pane.rename` memicu update label) | belum | belum | belum |
| Shift+F10 / tombol Menu di terminal: menu di sudut pane fokus, Esc mengembalikan fokus ke xterm | belum | belum | belum |
| Klien TUI lain dengan ukuran berbeda ikut terpasang: klik kanan menarget pane fokus, popover rename di rect hasil hitung ulang | belum | belum | belum |
| Ctrl+klik di macOS membuka menu pane fokus | n/a | belum | n/a |

### Indikator agent belum dilihat dan navigasi

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Agent pindah ke done/blocked di pane yang tidak terlihat: cincin muncul di space, tab herdr, tab session, dan daftar agent | belum | belum | belum |
| Cincin hilang setelah pane terlihat tanpa putus 1 detik dengan window fokus | belum | belum | belum |
| Ctrl/Cmd+Shift+] dan [ melompat ke agent belum-dilihat dulu, lalu urutan biasa | belum | belum | belum |
| Klik manual tepat setelah lompatan tidak membuat lompatan berikutnya salah arah | belum | belum | belum |
| Tooltip menampilkan status + "belum dilihat" | belum | belum | belum |

### Layout pane

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Terapkan preset 2x2 pada tab dengan pane yang cukup; preset dengan leaf lebih banyak dari pane dinonaktifkan dengan keterangan | belum | belum | belum |
| Simpan layout ("Simpan layout ini...") dengan nama; nama sama menanyakan ganti; terapkan layout tersimpan | belum | belum | belum |
| Hapus layout tersimpan (saat ini tanpa konfirmasi) | belum | belum | belum |

### Palet perintah

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Ctrl/Cmd+Shift+P membuka dan menutup palet; Esc menutup dan mengembalikan fokus | belum | belum | belum |
| Cari dan jalankan aksi (space baru, worktree baru, split, tutup pane, layout, tukar sisi) | belum | belum | belum |
| Layout rusak tampil nonaktif "(layout rusak)" | belum | belum | belum |
| Setelah aksi yang tidak memindahkan fokus, fokus kembali ke terminal; scrollbar daftar bisa di-drag | belum | belum | belum |

### Warna, branch, favorit

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Warna space dari menu (8 pilihan) tampil dan bertahan setelah restart | belum | belum | belum |
| Baris branch git tampil per worktree; berubah saat `git checkout` tanpa polling | belum | belum | belum |
| Branch ikut benar setelah pindah session (tidak basi) | belum | belum | belum |
| Favorit space dan session: bintang, daftar favorit, bertahan setelah restart | belum | belum | belum |
| Pencarian sidebar menemukan berdasarkan branch | belum | belum | belum |

### Mirror layout

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Pintasan, item tray "Tukar sisi", dan palet "Tukar sisi layout" menukar sisi sidebar | belum | belum | belum |
| Terminal tidak di-remount saat tukar (isi layar, scrollback, dan proses tetap) | belum | belum | belum |
| Resize sidebar lewat drag dan panah benar arahnya di kedua sisi | belum | belum | belum |
| Tombol toggle sidebar dan border pindah ke sisi yang benar | belum | belum | belum |
| Pilihan sisi bertahan setelah restart | belum | belum | belum |

### Lain-lain

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Menu dan dialog tidak mengambil pintasan global saat terbuka | belum | belum | belum |
| Fokus pindah ke space tetangga setelah space dikonfirmasi ditutup | belum | belum | belum |
| Buka folder tidak menjalankan executable; path Windows tanpa prefiks `\\?\` | n/a | n/a | belum |

### CSP (build rilis)

Jalankan build rilis atau `tauri build --debug`, buka devtools, dan pastikan konsol tanpa pelanggaran CSP.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Terminal xterm (renderer WebGL dan fallback DOM) tampil dan bisa diketik | belum | belum | belum |
| Viewer kode CodeMirror: highlight, cari `Ctrl+F`, lompat baris | belum | belum | belum |
| Markdown dengan diagram mermaid dan gambar lokal tampil | belum | belum | belum |
| Gambar PNG/JPEG/GIF/WebP di viewer tampil | belum | belum | belum |
| Font JetBrains Mono dan IBM Plex Sans terpakai (bukan fallback) | belum | belum | belum |
| Palet perintah, dialog simpan layout, penjelajah, cari file dan popover mention termuat saat pertama dipakai | belum | belum | belum |
