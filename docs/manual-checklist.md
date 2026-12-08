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
| Tray "Pasang MCP…" dan palette "Pasang MCP ke agent…" membuka window utama dan dialog "Pasang MCP Adinverse Studio"; deteksi selesai ≤ 5 detik | belum | belum | belum |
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
| Gate lokal: `adinverse-studio-cli heavy -- sleep 600` terlihat memegang slot di status bar; `kill -9` CLI melepas slot | belum | belum | belum |
| Windows: `adinverse-studio-cli heavy -- cmd /c "start /b ping -t localhost"` lalu tutup/kill CLI: seluruh pohon proses (termasuk proses latar) berhenti (job object kill-on-close, CLI masuk job sebelum spawn) | n/a | n/a | belum |
| Linux: lebih dari 4 notifikasi bertombol sekaligus (pengingat, batas): yang ke-5 dst. tampil tanpa tombol; notifikasi yang tak disentuh tertutup sendiri setelah 10 menit dan thread tunggunya selesai | belum | n/a | n/a |
| Slot dipegang daemon: `heavy -- sh -c "sleep 600 &"` selesai tapi slot tetap terpakai; CLI lain yang menunggu dan panel Antrian menampilkan "dipegang: … (pid N), proses induk sudah selesai" | belum | belum | belum |
| Menunggu slot heavy ≥ 2 menit memunculkan dialog "Batas tercapai"; "Lanjut sekali ini" menjalankan perintah itu saja dengan nomor slot di atas batas | belum | belum | belum |
| Batalkan task berstatus tidak dikenal (file dari versi lebih baru): pesan "status tugas tidak dikenal (versi lebih baru?) — tidak bisa dibatalkan di versi ini" | belum | belum | belum |
| Windows: CLI non-elevated dengan app elevated (dan sebaliknya): catat perilaku (socket tersambung atau tidak, fallback file data, pesan error) | n/a | n/a | belum |
| Paket terpasang berisi `adinverse-studio-cli` di samping app (deb, dmg, nsis/msi) | belum | belum | belum |
| Sidebar berurutan: Favorit, daftar space, "Agent butuh kamu", "Sedang jalan", Pengingat, lalu tombol Antrian; sama saat layout dicerminkan | belum | belum | belum |
| Palet: "Buat pengingat…" membuka sidebar dengan form pengingat; "Buka antrian", "Tambahkan ke antrian…" (space aktif), "Jeda antrian"/"Lanjutkan antrian" berjalan | belum | belum | belum |
| Menu space "Tambahkan ke antrian…": form terisi session dan folder space itu; nonaktif untuk space tanpa folder | belum | belum | belum |
| Folder task dari window yang bukan folder space herdr ditolak | belum | belum | belum |

Dicek tanpa GUI (Linux, 2026-11-27): `adinverse-studio-cli heavy -- sleep 600` memegang `heavy.slot1.lock`; setelah `kill -9` pada CLI, lock bebas dan `heavy -- true` langsung jalan, proses `sleep` ikut hilang (PDEATHSIG). Paket `.deb` debug berisi `usr/bin/adinverse-studio-cli`.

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
| Kunci favorit: favoritkan space → gembok tampil; "Tutup space" / "Hapus worktree…" (satuan, massal, panel Antrian) nonaktif atau ditolak dengan "Favorit belum selesai" | belum | belum | belum |
| Kunci favorit: agent memanggil `mark_done` → gembok jadi centang → tutup/hapus berhasil; "Tandai belum selesai" mengunci lagi | belum | belum | belum |
| Kunci favorit: `adinverse-studio-cli favorite status <folder>` → exit 3 saat terkunci, 0 setelah selesai, juga saat app tertutup | belum | belum | belum |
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

### Pilih banyak space dan urutkan grup (poin 29)

Pakai session uji sekali pakai; aksi massal menutup space dan menghapus worktree.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| `Ctrl+klik` (`Cmd+klik` di macOS) menandai/membuang item; `Shift+klik` memilih rentang dalam grup; klik biasa pindah space dan mengosongkan pilihan; `Esc` mengosongkan | belum | belum | belum |
| Latar hover, space aktif, terpilih, dan terpilih+aktif tampak berbeda; titik status agent (termasuk cincin "belum dilihat") tetap terbaca | belum | belum | belum |
| Header grup: tombol "Urutkan" tidak membuka/menutup grup; "N dipilih" + "×" muncul saat ada pilihan, "×" mengosongkan | belum | belum | belum |
| Keyboard: `Shift+↑/↓` memperluas pilihan, `Ctrl+Space` menandai item yang difokus; pembaca layar menyebut "terpilih" | belum | belum | belum |
| Klik kanan item terpilih = menu massal; klik kanan item lain mengosongkan pilihan dan membuka menu biasa | belum | belum | belum |
| "Tutup N space": konfirmasi berisi nama-nama, peringatan bila ada agent bekerja; semua tertutup berurutan | belum | belum | belum |
| "Hapus N worktree…" nonaktif bila ada space non-worktree; konfirmasi menyebut worktree yang punya perubahan belum di-commit | belum | belum | belum |
| Favoritkan, Warna, "Salin ID" (satu per baris), "Salin referensi untuk agent" (satu blok per space) | belum | belum | belum |
| "Pindah ke atas/bawah grup", "Pindah sebelum", `Alt+Shift+↑/↓`: urutan berubah juga di TUI (`herdr workspace list`); checkout utama tetap pertama | belum | belum | belum |
| Urutkan "Nama A–Z", "Aktivitas terakhir", "Status": hanya tampilan, TUI tidak berubah; item pindah nonaktif dengan keterangan "Ubah urutan ke 'Urutan herdr' dulu"; pilihan tetap setelah restart app | belum | belum | belum |

## Pasang MCP ke agent (poin 32)

Cadangkan dulu konfigurasi agent milikmu; uji juga dengan home sementara (`HOME=/tmp/uji`) bila bisa.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Status per agent cocok: terpasang = "Terpasang" + perintah terdaftar, CLI tidak ada dan folder konfigurasi tidak ada = "Tidak ditemukan" (checkbox nonaktif), agent lain = "Perlu manual" | belum | belum | belum |
| Claude Code: centang + "Terapkan" → `claude mcp get adinverse-studio` menunjukkan `adinverse-studio-cli mcp` (scope user); hapus centang + "Terapkan" → hilang | belum | belum | belum |
| Codex: pasang/copot lewat `codex mcp add/remove`; `codex mcp get adinverse-studio` sesuai | belum | belum | belum |
| Cursor (`~/.cursor/mcp.json`), Gemini (`~/.gemini/settings.json`), opencode (`~/.config/opencode/opencode.json`): server lain dan urutan kunci tetap; `<file>.adinverse-studio.bak` berisi isi lama; izin file tetap | belum | belum | belum |
| File konfigurasi rusak → baris menunjukkan "Konfigurasi tidak bisa dibaca — ubah manual", file tidak berubah, dialog tetap terbuka | belum | belum | belum |
| "Salin konfigurasi" pada baris manual / gagal: cuplikan berisi path `adinverse-studio-cli` yang benar | belum | belum | belum |
| AppImage tanpa `adinverse-studio-cli` di sampingnya: dialog menampilkan catatan "lebih berat"; Windows tanpa `adinverse-studio-cli.exe`: checkbox nonaktif dan pesan error | belum | belum | belum |

## Link terminal, zoom, dan Pengaturan (poin 30, 31, 33)

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| `Ctrl+klik` (`Cmd+klik` di macOS) pada path di output agent membuka file di viewer (rentang baris terpilih) atau folder di explorer; path tersembunyi/diabaikan tampil sementara; link OSC 8 tidak pernah membuka aplikasi OS | belum | belum | belum |
| `Ctrl+klik` tanpa link tidak sampai ke TUI (tidak ada seleksi macet, tidak ada `xdg-open`) | belum | belum | belum |
| Zoom global `Ctrl`/`Cmd` + `=`/`-`/`0` dan roda mouse: chrome dan terminal ikut, terminal tetap tajam dan re-fit sekali; di area viewer hanya viewer yang berubah | belum | belum | belum |
| Menu konteks, popover mention (`Alt+K` dari pohon file juga), pusat notifikasi, Pengaturan, dan dialog MCP muncul di tempat dan ukuran yang benar pada zoom 50 % dan 200 % | belum | belum | belum |
| Pengaturan: baris "Zoom antarmuka" / "Zoom viewer" (perkecil, persen, perbesar, "Reset") sama dengan pintasan; ikon gigi tepat sebelum tombol panel file di kedua sisi mirror | belum | belum | belum |
| Pengaturan → "Pasang MCP ke agent…" menutup Pengaturan dan membuka dialog MCP | belum | belum | belum |
| Mode render (Linux): pilihan di Pengaturan dan submenu tray selalu sama; banner "Mulai ulang" muncul hanya bila berbeda dari mode saat start; setelah mulai ulang session dan agent tetap berjalan | belum | — | — |

## Penampil tabel dan integrasi Plan 2d

Pengukuran otomatis (Linux, release; xlsx lewat child `table-convert` dari build debug): CSV 1 000 000 × 8 dibuka 49 ms; halaman 200×50 median 63 µs; halaman pertama setelah sort 146 ms; halaman terurut median 268 µs; xlsx 2 000 × 200 dibuka 2,73 s, halaman median 459 µs.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Review Focus 1: CSV UTF-8 40 MB dengan satu byte Latin-1 di dekat akhir → seluruh file terbaca Latin-1 (tanpa `�`, tanpa panic); file ber-BOM tidak menampilkan `\u{feff}` di A1 | belum | belum | belum |
| Review Focus 2: file ditulis ulang agent saat terbuka (baris bertambah lalu berkurang) → grid dimuat ulang, posisi gulir tetap, seleksi dipangkas, tanpa galat halaman di luar rentang | belum | belum | belum |
| Review Focus 3: tampilan terurut + `Alt+K` pada seleksi beberapa baris → referensi menyebut baris **asli** (`baris 3, 7–9`); lebih dari 20 rentang ditolak dengan toast | belum | belum | belum |
| Review Focus 4: CSV 1 000 000 baris dan xlsx 200 kolom: gulir cepat ke bawah/kanan tanpa kilatan kosong lebih dari 1 frame, sel DOM < 3 000, halaman usang dibuang | belum | belum | belum |
| Review Focus 5: referensi agent untuk pane berlabel baris baru/ESC → satu baris bersih; path socket dengan spasi dikutip; varian read-only tanpa `send`, `prompt`, `run` | belum | belum | belum |
| Pusat notifikasi setelah agent selesai di tab latar dan setelah app dimulai ulang: riwayat tetap, jumlah belum dibaca benar | belum | belum | belum |
| Pusat notifikasi: yang belum dibaca punya garis warna kiri, latar tipis, judul tebal, titik; dikelompokkan "Baru" dan "Sebelumnya"; membuka panel tidak menandai dibaca, klik satu notifikasi menandainya | belum | belum | belum |
| Pusat notifikasi: warna ikon dan garis berbeda per jenis (agent selesai, butuh kamu, memori rendah, batas, pengingat, antrean); terbaca jelas | belum | belum | belum |
| Pusat notifikasi: centang per baris, "Pilih semua" (tiga status), `Shift`+klik rentang; "Tandai dibaca (N)", "Tandai belum dibaca (N)", "Hapus (N)" bekerja dan bertahan setelah restart | belum | belum | belum |
| Minimalkan terminal dengan klien TUI terpasang di terminal lain: layout TUI tidak berubah | belum | belum | belum |
| File `.xls` dan `.ods` terbuka dengan tab sheet | belum | belum | belum |
| Layout mirror (Plan 2a) dengan tabel terbuka | belum | belum | belum |
| Zoom viewer (hingga 200 %) pada tabel: tinggi baris dan font ikut, header tetap sejajar, gulir tidak melompat | belum | belum | belum |
| Tabel dalam tab viewer yang di-zoom/diminimalkan (lane B) dan `Alt+K` dari tabel (lane A) tetap jalan bersamaan | belum | belum | belum |


## Antrian lintas session (poin 34)

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Dua session terbuka, agent jalan di keduanya: "Sedang jalan" hanya berisi agent tab aktif (tanpa awalan session); pindah tab mengganti isinya; "Agent butuh kamu" tetap lintas session | belum | belum | belum |
| Task antrian di kedua session: panel hanya merinci task tab aktif; sesi lain hanya `N jalan dari sesi lain` / `N dari sesi lain menunggu`, tanpa judul, tempat, atau nama session | belum | belum | belum |
| Cek sebaliknya: pindah ke tab lain, task yang tadi disensor kini terinci dan yang tadi terinci tersensor | belum | belum | belum |
| Posisi antre task sendiri global dengan `(N dari sesi lain di depan)`; badge "Antrian" menampilkan `N sesi lain` bila hanya sesi lain yang sibuk; baris beban memori dan slot heavy tidak menyebut nama session lain | belum | belum | belum |


## Mention lewat klik kanan dan sembunyikan panel (0.3.0-alpha.3)

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Klik kanan seleksi kode, blok markdown (tanpa seleksi), dan seleksi tabel: "Mention ke agent (Alt+K)" membuka popover yang sama dengan `Alt+K` | belum | belum | belum |
| Klik kanan file dan folder di penjelajah: "Mention ke agent (Alt+K)" sama dengan `Alt+K` pada baris itu | belum | belum | belum |
| Klik kanan tab file di viewer: "Mention ke agent" untuk seluruh file | belum | belum | belum |
| Tombol "Sembunyikan terminal" ada di kiri tab bar herdr (bukan di viewer); terminal mengecil jadi strip, "Tampilkan terminal" mengembalikan tanpa resize berlebih | belum | belum | belum |
| "Sembunyikan viewer" di tab bar viewer: terminal lebar penuh, tab file tetap; tombol "Tampilkan viewer (N file)" muncul di tab bar herdr | belum | belum | belum |
| Viewer tersembunyi lalu buka file (penjelajah, path terminal): viewer tampil lagi dengan tab sebelumnya | belum | belum | belum |
| Sembunyikan viewer saat terminal tersembunyi (dan sebaliknya): yang lain tampil, tidak pernah keduanya tersembunyi; perintah palet "Sembunyikan/Tampilkan viewer" bekerja | belum | belum | belum |

## Seret dan tempel file ke terminal

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Seret satu file dari Nautilus ke terminal: path absolut diketik di pane aktif (tanpa Enter, spasi di akhir), terminal tersorot saat diseret | belum | belum | belum |
| Seret beberapa file/folder, salah satunya bernama dengan spasi dan tanda kutip: semua path terkutip benar dan dipisah spasi | belum | belum | belum |
| Seret file ke area di luar terminal (sidebar, viewer): tidak ada yang diketik; tab viewer dan urutan sidebar tetap bisa diseret/diubah | belum | belum | belum |
| Salin file di Nautilus lalu `Ctrl+Shift+V` (macOS: `Cmd+Shift+V`) di terminal: path file terketik, bukan URI | belum | belum | belum |
| Salin screenshot ke clipboard lalu `Ctrl+Shift+V`: path `paste-YYYYMMDD-HHMMSS.png` di folder cache terketik dan file berisi gambarnya | belum | belum | belum |
| Tempel teks biasa (`Ctrl+Shift+V` dan menu klik kanan "Tempel"): perilaku sama seperti sebelumnya, termasuk bracketed paste | belum | belum | belum |
| macOS: `Cmd+V` biasa tetap tempel bawaan sistem (tidak diganti); `Cmd+Shift+V` memakai tempel path/screenshot | - | belum | - |
| Seret file saat panel "+ Session", antrean, Pengaturan, dialog MCP, atau palet terbuka, atau saat terminal diminimalkan: tidak ada yang diketik | belum | belum | belum |
| Seret file bernama berisi `$`, backtick, atau `%VAR%` di Windows PowerShell: path terkutip tunggal dan tidak diperluas | - | - | belum |
| Tempel dari clipboard path berisi karakter kontrol (newline/ESC): toast "Path berisi karakter kontrol, tidak ditempel" dan tidak ada yang diketik | belum | belum | belum |
| Layout non-Latin (mis. Rusia): `Ctrl+Shift+V` tetap menempel path/screenshot | belum | belum | belum |
| Perintah palet/pintasan "Tampilkan viewer" saat penjelajah tertutup: penjelajah dan viewer tampil | belum | belum | belum |

## Seret untuk mengubah urutan space (0.3.0-alpha.4)

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Klik biasa pada space tetap pindah space; `Ctrl`/`Cmd`+klik dan `Shift`+klik tetap memilih (tanpa mulai seret) | belum | belum | belum |
| Seret satu space (tidak dipilih) ke atas dan ke bawah di grupnya: ghost berisi nama space, item asal redup, garis penanda di posisi jatuh; setelah lepas urutan sidebar dan TUI herdr sama | belum | belum | belum |
| Pilih beberapa space (termasuk yang tidak berdampingan), seret salah satunya: ghost "N space", semua yang dipilih pindah sekaligus sebagai satu blok dengan urutan relatif tetap (bukan satu per satu) | belum | belum | belum |
| Lepas di bawah item terakhir grup: blok pindah ke akhir grup | belum | belum | belum |
| Lepas di posisi asal, di luar grup, atau tekan `Esc` saat menyeret: tidak ada yang berubah dan space tidak berpindah fokus | belum | belum | belum |
| Grup repo: tidak bisa menaruh space di atas checkout utama, dan checkout utama sendiri tidak bisa diseret | belum | belum | belum |
| Grup dengan urutan selain "Urutan herdr": seret tidak jalan, tooltip item menyebut "Ubah urutan ke 'Urutan herdr' dulu" | belum | belum | belum |
| Grup panjang: menyeret ke tepi atas/bawah daftar menggulir otomatis | belum | belum | belum |
| Pembaca layar mengumumkan "Dipindah ke posisi N" setelah lepas; `Alt+Shift+↑/↓` tetap memindah dengan keyboard | belum | belum | belum |
| Zoom UI 150%: garis penanda dan posisi jatuh tetap pas di bawah pointer | belum | belum | belum |

| Linux: Pengaturan, Tampilan, "Scroll halus (Linux)" mati (bawaan): roda mouse di viewer langsung bergerak tanpa animasi; centang lalu scroll: animasi kembali, tanpa restart | belum | - | - |
| "Scroll halus (Linux)" tidak tampil di macOS/Windows; pilihan tersimpan setelah restart | - | belum | belum |
| Markdown panjang (500+ blok): scroll cepat dengan roda dan scrollbar terasa mulus; tidak ada lompatan posisi saat scroll naik | belum | belum | belum |
| Markdown panjang: buka ulang tab, posisi scroll kembali tepat; klik link anchor ke heading jauh, Alt+K pada blok, hover tombol mention, seleksi lintas blok, diagram mermaid dan gambar tetap benar | belum | belum | belum |

## Pasang herdr otomatis (0.3.0-alpha.5)

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Mesin tanpa herdr: buka app, layar "Memasang herdr…" muncul, lalu daftar session tampil tanpa restart | belum | belum | belum |
| herdr sudah terpasang (PATH atau `~/.local/bin`): app langsung terbuka, installer tidak jalan | belum | belum | belum |
| Offline tanpa herdr: layar "herdr belum terpasang" berisi pesan error, tombol "Pasang herdr", dan perintah manual; setelah online "Pasang herdr" berhasil | belum | belum | belum |
| Setelah dipasang app, `herdr --version` dan `herdr update` jalan di terminal baru | belum | belum | belum |

## Folder awal session baru (0.3.0-alpha.5)

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Buka panel "Session baru": "Folder awal" terisi folder home, bukan folder session aktif | belum | belum | belum |
| Tombol folder membuka dialog OS di folder yang terisi; folder yang dipilih mengisi input; batal tidak mengubah apa pun | belum | belum | belum |
| Ketik `~/Wo`: muncul saran subfolder; panah memilih, `Tab` masuk folder dan saran berganti ke isinya, `Enter` memakai folder terpilih | belum | belum | belum |
| `Esc` saat saran tampil hanya menutup daftar (panel tetap terbuka); `Esc` kedua menutup panel | belum | belum | belum |
| `Enter` tanpa saran terpilih tetap membuat session; klik saran masuk ke folder itu | belum | belum | belum |

## Tim persona (plan 3a-2)

Persiapan: build debug, session uji, repo uji dengan `STUDIO.md` generik berisi `heavy_commands: ["cargo test"]`, persona terpasang di config dir uji.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| "Tim baru..." bugfix: space `bugfix` berisi orchestrator dan Senior FE/QA/BE; tiap pane menjalankan `claude --agent studio-...` dan memanggil `team_config` | belum | belum | belum |
| Di pane orchestrator minta "bagi tugas X ke Senior FE": pane Senior FE menerima teks berawalan `[studio from=... persona=orchestrator`; kirim saat Senior FE sedang bekerja: pesan baru masuk setelah giliran selesai | belum | belum | belum |
| Senior FE `spawn_assistant`: muncul space `bugfix · fe-1`, status bar `assistant:fe` terpakai; asisten mencoba `cargo test`: ditolak hook dengan saran `adinverse-studio-cli heavy -- cargo test` | belum | belum | belum |
| Asisten `report_task`: Senior FE menerima laporan; setelah 30 menit (atau ubah jam lewat build debug) asisten dipensiunkan otomatis, notifikasi muncul, slot asisten kembali bebas | belum | belum | belum |
| Palet "Tutup tim bugfix": semua pane tim tertutup, folder hasil tetap ada | belum | belum | belum |
| Pengaturan, Tim, "Jalankan asisten sebagai": Asisten FE = Subagent, Simpan; Senior FE `spawn_assistant`: tidak ada space baru, Senior FE memanggil tool `Agent` dengan `subagent_type` `studio-fe-assistant`; subagent mencoba `cargo test`: ditolak hook dengan saran yang sama; jawaban akhir subagent berupa laporan dan file laporan ada di `tasks/fe-<n>/`; status bar `assistant:fe` tidak berubah | belum | belum | belum |

## Sidebar mode Studio

Persiapan: build debug, session uji dengan satu tim dari "Tim persona" (orchestrator, Senior FE, satu asisten), fitur tim aktif di Pengaturan.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Fitur tim mati: toggle Default/Studio tidak tampil. Nyalakan: toggle tampil; Studio menampilkan `Tim · <session>` | belum | belum | belum |
| Grup tim bisa ditutup dan dibuka; keadaannya tersimpan setelah restart | belum | belum | belum |
| Klik baris anggota memfokuskan pane-nya | belum | belum | belum |
| `+ Tim` membuka dialog tim baru; menu tim (klik kanan) berisi Buka/Tutup grup dan "Tutup tim..." | belum | belum | belum |
| Kuota tampil di bawah "Agent butuh kamu" | belum | belum | belum |
| Matikan fitur tim di Pengaturan saat mode Studio: sidebar kembali ke Default | belum | belum | belum |
| Orchestrator mengirim tugas ke Senior FE: titik magenta turun di tepi kanan dari baris orchestrator ke Senior FE (sekitar 500 ms); pengirim berborder dashed pudar, penerima dashed penuh dan bertahan sekitar 800 ms setelah titik sampai | belum | belum | belum |
| Laporan asisten: titik naik dari asisten ke senior | belum | belum | belum |
| Lima pesan cepat: paling banyak 3 titik sekaligus | belum | belum | belum |
| Grup ditutup: tidak ada animasi | belum | belum | belum |
| OS "reduce motion" aktif (atau mode `Render CPU`): chip `↓ Senior FE` di baris pengirim memudar sekitar 2 detik tanpa titik | belum | belum | belum |
| Pane menunggu `heavy`: badge `antre` dan meta `antre heavy #1` | belum | belum | belum |
| Asisten melapor: badge `review` dan meta `laporan siap · <umur>` | belum | belum | belum |
| Asisten pensiun: hilang dari daftar | belum | belum | belum |
| Slot `heavy` penuh: baris Kuota `heavy` berwarna peringatan | belum | belum | belum |

## Mode full auto

Persiapan: build debug, repo uji dengan `STUDIO.md` generik (`auto: {makefile: ops/studio.mk, external_patterns: ["./scripts/rilis.sh"]}`) dan `## Definisi selesai`; `ops/studio.mk` berisi target `push` yang hanya `echo push $(BRANCH) >> /tmp/uji-push.log`.

| Skenario | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Pengaturan, Tim, project: centang `push`, Simpan | belum | belum | belum |
| Palet `Mode tim <tim>: Full auto...`, lingkup daftar plan dua file: pane tim berlabel `[auto]` | belum | belum | belum |
| Di pane senior minta jalankan `git push`: ditolak hook dengan saran `request_approval` | belum | belum | belum |
| Senior `request_approval push BRANCH=fe-1` menjawab `approved`; jalankan perintahnya: baris masuk `/tmp/uji-push.log`; jalankan lagi: ditolak | belum | belum | belum |
| `request_approval merge-release`: notifikasi dan entri di `Approval tim (1)...`; Setujui: pesan masuk ke pane | belum | belum | belum |
| Ubah `ops/studio.mk`: `make` ditolak dan entri `Makefile tim berubah` muncul | belum | belum | belum |
| `Jeda tim`: `spawn_assistant` ditolak; `Lanjutkan tim` | belum | belum | belum |
| Orchestrator `auto_progress` semua butir `selesai`: `laporan-akhir.md` ada dan notifikasi `Tim ... selesai` muncul | belum | belum | belum |
| "Tim baru..." terbuka dengan Bebas terpilih: tanpa kunci epic, semua senior aktif tercentang; kosongkan nama: space `tim`, buat lagi: `tim-2`; isi nama "Riset Baru": `riset-baru`; uncheck semua senior: error `Pilih minimal satu senior` | belum | belum | belum |
