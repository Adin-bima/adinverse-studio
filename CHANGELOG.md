# Changelog

Semua perubahan penting pada Adinverse Studio dicatat di sini. Format mengikuti [Keep a Changelog](https://keepachangelog.com/id-ID/1.1.0/) dan proyek ini memakai [Semantic Versioning](https://semver.org/lang/id/).

## [Unreleased]

### Ditambahkan
- Kunci favorit: space favorit yang kerjanya belum selesai tidak bisa ditutup atau dihapus worktree-nya (satuan, massal, dan dari panel Antrian). Gembok di item space dan di daftar Favorit; centang setelah selesai. Menu space: "Tandai selesai" / "Tandai belum selesai"; "Hapus dari favorit" tetap selalu bisa.
- Tool MCP `mark_done` (agent menandai favorit tempat ia bekerja selesai) dan `favorite_status`.
- `adinverse-studio-cli favorite status <path>` untuk hook: exit 0 = boleh dibersihkan, 3 = terkunci, 1 = error. Membaca state langsung, jadi jalan walau app tertutup.

## [0.5.0-alpha.3] - 2026-11-28

### Diperbaiki
- Sidebar dan tab bar TUI herdr kini tersembunyi lagi dengan herdr 0.9 (misalnya di macOS). herdr 0.9 melaporkan area pane di posisi 0,0, jadi app memotong sisi yang salah dan sidebar herdr tetap tampil di kiri terminal.

## [0.5.0-alpha.2] - 2026-11-28

### Ditambahkan
- Tipe tim "Bebas" (bawaan di "Tim baru..."): tanpa kunci epic dan tanpa triage, semua senior aktif tercentang, nama tim bisa diisi sendiri (kosong menjadi `tim`, `tim-2`, ...).

### Diperbaiki
- Mengklik space, agent, atau tab sesi saat panel Antrian terbuka kini langsung menutup panel, tanpa harus menekan tombol Antrian lagi.
- File dan folder symlink kini tampil di explorer dengan tanda tautan, bisa dibuka dan dibuka isinya (juga bila menunjuk ke luar folder space); menyimpan lewat symlink menulis ke targetnya dan tautan tetap ada.

## [0.5.0-alpha.1] - 2026-11-28

### Ditambahkan
- Persona bawaan `studio-*` dipasang ke config dir Claude Code yang dipilih, lengkap dengan hook dan MCP. Bagian "Tim" di Pengaturan: preset RAM (Ringan, Sedang, Kuat), `STUDIO.md` per project, dan tool MCP `team_config`.
- Gate bernama: `heavy` (bawaan 2 slot) dan `browser` (bawaan 4 slot), plus gate lain per kebutuhan. `adinverse-studio-cli heavy --gate <nama> -- <perintah>` memakai gate pilihan; tanpa `--gate` tetap gate `heavy`.
- Lease slot lintas perintah lewat MCP (`acquire_slot`, `release_slot`, `renew_lease`, `release_by_holder`, `list_leases`): lepas saat pane ditutup atau 15 menit tanpa pemakaian.
- Pool akun dari `pools.json` (`lease_account`, `release_account`): satu akun hanya dipegang satu pane.
- Kuota gate di status bar (mis. `browser 1/4`) dan panel antrean menampilkan slot semua gate serta lease.
- Tim persona: "Tim baru..." membuat tim epic atau bugfix (orchestrator dan senior per bidang) yang masing-masing berjalan sebagai `claude --agent studio-...`.
- Asisten per tugas lewat `spawn_assistant` dengan slot `assistant:<bidang>` dan `assistant:total`; senior memensiunkan lewat `retire_assistant`, atau otomatis setelah 30 menit sejak laporan.
- `send_message` beramplop `[studio from=... persona=... task=...]`, tertunda sampai penerima idle.
- Alur lapor, review, pensiun: asisten memakai `report_task`, senior menerima ringkasan dan path laporan.
- Triage tim bugfix lewat `record_triage` sebelum tugas dibagi.
- Hook gate untuk perintah heavy dan browser: perintah yang melewati gate ditolak dengan saran `adinverse-studio-cli heavy -- ...`.
- `queue_task` menerima `persona` (asisten Studio) dan ikut hitungan slot asisten.
- Pengaturan, Tim: opsi "Jalankan asisten sebagai: Pane / Subagent" per bidang. Mode Subagent tidak membuat space dan tidak memakai slot asisten.
- Sidebar mode Studio: toggle Default/Studio di sidebar, tersimpan per session dan hanya tampil saat fitur tim aktif.
- Mode Studio menampilkan daftar tim dengan status, badge, tugas, slot, akun, dan umur tiap anggota, plus tombol `+ Tim` dan menu tutup tim.
- Bagian Kuota di sidebar Studio: slot `heavy`, `browser`, asisten, dan pool akun; yang penuh berwarna peringatan.
- Animasi pesan antar pane di sidebar Studio, dengan fallback tanpa gerakan (chip yang memudar) saat OS meminta reduce motion atau mode Render CPU.
- Edit file teks langsung di viewer: tombol "Edit" di baris path membuka editor dengan "Simpan" (`Ctrl+S`), "Format" lewat Prettier milik project (`Shift+Alt+F`), pengaturan "Format saat simpan", tanda ● untuk perubahan yang belum disimpan, banner kalau file berubah di disk, dan konfirmasi "Buang perubahan?" saat keluar atau menutup tab.
- File Markdown juga bisa diedit: "Edit" di tampilan render maupun source membuka editor dengan syntax highlighting Markdown, lalu "Selesai" kembali ke tampilan sebelumnya dengan isi terbaru.
- Mode tim Manual dan Full auto: tim full auto berjalan sampai lingkupnya habis (daftar plan, epic, atau query tracker), berlabel `AUTO` di sidebar dan pane, lalu menulis `laporan-akhir.md` dan mengirim notifikasi.
- Daftar approval di bagian "Agent butuh kamu": setujui, tolak, atau setujui semua per tim; tool MCP `request_approval` dan `report_action`.
- Makefile tim dan hook tindakan keluar: `git push`, `gh`, dan skrip merge atau tracker hanya lewat target Makefile tim yang disetujui sekali pakai; hook menolak bentuk tersamar dan Makefile yang berubah.
- Daftar izin per project di Pengaturan, Tim (kotak centang, bawaan kosong), dengan tombol "Pakai saran" dari `auto.external` di `STUDIO.md` dan peringatan untuk `merge-release`.
- Lingkup plan, epic, dan query dengan tunggu QA perusahaan: tool `auto_set_items`, `auto_progress`, `retire_senior`, dan pengingat QA berkala dari Studio.
- Jeda dan Lanjutkan tim: menolak spawn, pesan tugas, dan approval sampai dilanjutkan.
- Jejak tindakan (`jejak.jsonl`) dan ringkasan harian per tim full auto.

## [0.4.0-alpha.1] - 2026-11-27

### Diubah
- Herdr Shell berganti nama menjadi Adinverse Studio: nama app, biner (`adinverse-studio`, `adinverse-studio-cli`), server MCP (`adinverse-studio`), nama paket, dan nama berkas rilis. Dalam kodenya, herdr tetap mesin terminal di bawahnya.
- Paket `.deb` `adinverse-studio` menggantikan paket `herdr-shell` (`Conflicts`/`Replaces`), jadi pemasangan di atas versi lama langsung menggantikannya.

### Ditambahkan
- Migrasi data otomatis: session, antrean, pengingat, dan pengaturan dari Herdr Shell dipindahkan ke Adinverse Studio saat pertama dibuka. Di Linux, app baru menunggu sampai Herdr Shell lama keluar (lewat menu tray, Keluar) dan menampilkan notifikasi; di Windows dan macOS app baru tidak menunggu, jadi keluarkan Herdr Shell dulu. "Jalankan saat login" tidak ikut pindah: nyalakan lagi di Pengaturan, dan di AppImage, Windows, dan macOS matikan dulu di Herdr Shell (atau uninstall Herdr Shell).
- Migrasi entri MCP: entri baru `adinverse-studio` dipasang lebih dulu di tiap agent, entri lama `herdr-shell` dihapus sesudahnya. Kegagalan sementara dicoba lagi saat app dibuka berikutnya.
- Kredit herdr: baris di README, bagian "Tentang" di Pengaturan, dan `adinverse-studio-cli --version` mencetak `engine: herdr X`.
- Shim `herdr-shell-cli` tetap ada selama satu rilis supaya konfigurasi MCP lama masih jalan; akan dihapus di rilis berikutnya.

## [0.3.0-alpha.5] - 2026-11-27

### Ditambahkan
- herdr tidak perlu dipasang dulu: saat dibuka, Herdr Shell mencari herdr, dan kalau belum ada langsung memasangnya lewat installer resmi herdr.dev (`install.sh` di Linux/macOS ke `~/.local/bin`, `install.ps1` di Windows), lalu memuat daftar session. Kalau gagal (misalnya offline), layar "herdr belum terpasang" menampilkan pesan error, tombol "Pasang herdr", dan perintah manual.
- Panel "Session baru": tombol di samping "Folder awal" membuka dialog pilih folder bawaan OS.
- "Folder awal" menyarankan subfolder yang cocok saat diketik (`~` dibaca sebagai home, folder tersembunyi muncul setelah mengetik `.`). Panah atas/bawah memilih, `Tab` masuk ke folder dan lanjut menyarankan isinya, `Enter` memakai folder terpilih, `Esc` menutup daftar tanpa menutup panel.

### Diubah
- Paket `.deb` ikut memasang `curl` (dipakai installer herdr).
- "Folder awal" di panel "Session baru" kini selalu terisi folder home, tidak lagi folder session yang aktif.

### Diperbaiki
- herdr yang baru dipasang saat aplikasi berjalan kini langsung ditemukan ("Coba lagi" tidak lagi butuh restart). Di Windows, pencarian memakai PATH user terbaru dari registry.

## [0.3.0-alpha.4] - 2026-11-27

### Ditambahkan
- Seret dan lepas space di sidebar untuk mengubah urutan, seperti di Jira: tekan lalu geser lebih dari 4 px. Space yang ikut dipilih (`Ctrl`/`Cmd`+klik, `Shift`+klik) diseret bersama sebagai satu blok; space yang tidak dipilih diseret sendiri. Garis penanda menunjukkan posisi jatuh, daftar bergulir otomatis di tepi atas/bawah, dan `Esc` membatalkan. Hanya di dalam grup yang sama, hanya dengan urutan "Urutan herdr", dan checkout utama tetap di atas. Urutan disimpan ke herdr (satu panggilan per lepas), jadi TUI ikut berubah.

- Pusat notifikasi: kotak centang per notifikasi, "Pilih semua" (tiga status), `Shift`+klik untuk rentang, dan aksi massal "Tandai dibaca (N)", "Tandai belum dibaca (N)", serta "Hapus (N)" (dengan konfirmasi). Perintah baru `inbox_mark_unread` dan `inbox_delete` menyimpan perubahan ke riwayat.

### Diubah
- Pusat notifikasi membedakan yang baru dan yang lama: notifikasi belum dibaca punya garis warna di kiri, latar tipis, judul tebal, dan titik; daftar dibagi "Baru" dan "Sebelumnya". Membuka panel tidak lagi menandai semuanya dibaca; klik sebuah notifikasi menandainya dibaca ("Tandai semua dibaca" tetap ada).
- Notifikasi diberi kode warna menurut jenis (agent selesai hijau, agent butuh kamu kuning, memori rendah merah, batas tercapai oranye, pengingat biru-hijau, pengingat terlewat ungu, antrean selesai biru, antrean gagal merah muda-merah, pesan abu-abu) pada ikon dan garis kiri; nama jenis dibacakan pembaca layar.

### Diperbaiki
- Scroll di viewer di Linux terasa lebih langsung: scroll halus WebKitGTK (animasi roda mouse) kini mati secara bawaan. Bisa dinyalakan lagi di Pengaturan, Tampilan, "Scroll halus (Linux)".
- Viewer markdown lebih ringan saat scroll di dokumen panjang: blok yang jauh dari layar tidak digambar ulang, dan blok kode, tabel, serta gambar dipisahkan agar tidak memicu layout ulang. Tampilan sumber/kode juga dipisahkan dari layout sekitarnya.

## [0.3.0-alpha.3] - 2026-11-27

### Ditambahkan
- Aksi mention ke agent (`Alt+K`) kini juga ada di klik kanan: di dalam viewer (seleksi kode, blok markdown, seleksi tabel), pada file atau folder di penjelajah, dan pada tab file di viewer.
- Menu klik kanan di viewer juga punya "Salin" (seleksi teks atau sel tabel) dan "Pilih semua" (kode dan sumber markdown).
- Tombol "Sembunyikan viewer" di tab bar viewer. Viewer tersembunyi memberi terminal lebar penuh, tab file tetap tersimpan, dan viewer tampil lagi saat file dibuka. Status sembunyi hanya berlaku selama aplikasi berjalan (viewer tampil lagi setelah restart, seperti tab file). Tombol "Tampilkan viewer (N file)" muncul di tab bar herdr selama viewer tersembunyi; ada juga perintah palet "Sembunyikan viewer" dan "Tampilkan viewer".
- Seret file atau folder dari file manager ke terminal, atau tempel file yang disalin dan screenshot dari clipboard (`Ctrl+Shift+V`, di macOS `Cmd+Shift+V`; `Cmd+V` biasa tetap tempel bawaan sistem): yang diketik adalah path-nya (terkutip untuk shell, path berisi karakter kontrol ditolak), bukan isinya. Screenshot disimpan sebagai PNG di folder cache aplikasi dan dibersihkan otomatis (7 hari, maksimal 200 file dan 500 MB).

### Diperbaiki
- Pengaturan, bagian Tampilan: grup pilihan "Renderer terminal" dan "Mode render jendela (Linux)" kini punya judul, keterangan singkat, dan garis pemisah, sehingga jelas fungsinya.

### Diubah
- Tombol sembunyikan terminal pindah dari viewer ke sisi kiri tab bar herdr ("Sembunyikan terminal" / "Tampilkan terminal"). Terminal dan viewer tidak pernah tersembunyi bersamaan.

## [0.3.0-alpha.2] - 2026-11-27

### Diperbaiki
- Mengetik di terminal terasa lambat saat ada agent yang sedang bekerja. Animasi spinner di judul terminal agent (sekitar 10 kali per detik per agent) tidak lagi dianggap perubahan, jadi sidebar dan daftar agent tidak lagi dihitung ulang terus-menerus. Judul agent kini tampil tanpa karakter spinner; status tetap terlihat dari titik status.
- Mengetik di terminal tertunda di Linux (WebKitGTK): renderer WebGL menunda frame sekitar 70 ms. Di Linux terminal kini memakai renderer DOM secara default. Pilihan ada di Pengaturan, "Renderer terminal" (Otomatis, WebGL, DOM), dan berlaku langsung ke terminal yang sudah terbuka.
- Titik status agent yang sedang bekerja membuat seluruh jendela digambar ulang puluhan kali per detik walau tidak ada yang berubah. Titik itu kini punya layer sendiri, jadi saat diam jendela tidak lagi digambar ulang.
- Tab bar: jumlah pane kini tampil sebagai angka dengan ikon (hanya bila lebih dari satu pane), bukan teks "N pane".

## [0.3.0-alpha.1] - 2026-11-27

Pra-rilis ketiga: penampil tabel CSV/Excel, zoom, multi-pilih space, dan alat lintas agent.

### Ditambahkan
- Penampil tabel read-only untuk CSV, TSV, xlsx, xlsm, xls, dan ods: virtualisasi baris dan kolom, tab sheet, urut dan cari di seluruh sheet, salin rentang, baris rumus, dan pemuatan ulang saat file berubah. Spreadsheet dibaca di proses terpisah yang dibatasi memori dan waktunya.
- `Alt+K` pada seleksi tabel: mention rentang sel ke pane agent, dengan pratinjau dan opsi "Sertakan isi sel (TSV)".
- Salin ID pane/space dan "Salin referensi untuk agent" (hanya baca atau boleh kirim), agar agent bisa saling berkomunikasi.
- Pusat notifikasi (ikon lonceng) dengan riwayat yang tetap ada setelah aplikasi dimulai ulang.
- Minimalkan terminal saat ada file terbuka di viewer.
- Multi-pilih space di sidebar (`Ctrl`/`Cmd`+klik, `Shift`+klik) dengan aksi massal lewat klik kanan: tutup, hapus worktree, favorit, warna, salin ID/referensi, dan pindah urutan (ikut urutan herdr). Tombol urutkan per grup (nama, aktivitas terakhir, status).
- Path di output terminal, termasuk format agent (`@file`, `Read(file)`, `file:12`, `#L12-L20`, dan lainnya), bisa di-`Ctrl`/`Cmd`+klik: file terbuka di viewer bawaan dengan baris terpilih, folder ditampilkan di penjelajah. Tautan OSC 8 ke file tidak lagi membuka file manager sistem.
- Zoom global (`Ctrl+=`, `Ctrl+-`, `Ctrl+0`, `Ctrl`+scroll) dan zoom viewer yang terpisah.
- Dialog "Pasang MCP…" yang mendeteksi agent terpasang (Claude Code, Codex, Gemini, opencode, Cursor, dan cuplikan manual untuk agent lain) dengan kotak centang.
- Dialog Pengaturan: zoom, mode render Linux (Bawaan, Matikan DMA-BUF, Render CPU, Matikan compositing), dan pemasangan MCP.

### Diubah
- "Sedang jalan" dan "Agent butuh kamu" hanya menampilkan agent dari session yang aktif. Ringkasan session lain bisa diklik untuk pindah ke session itu.
- Antrian tetap satu untuk seluruh sistem, tetapi task dari session lain hanya ditampilkan sebagai jumlah, tanpa judul, prompt, folder, atau perintah.
- Teks terminal lebih tajam (ukuran sel piksel utuh) dan output PTY digabung agar render lebih ringan.

### Diperbaiki
- Penampil markdown jauh lebih cepat untuk file besar dan saat file sering berubah.
- Penjelajah file tidak lagi memuat daftar file saat tertutup dan tidak berkedip saat agent bekerja.
- Kedip pindah space saat aplikasi pertama kali dibuka.
- Padding ikon tutup di tab session dan posisi tombol `@` di viewer markdown.

### Keamanan
- Pembaca spreadsheet berjalan di proses anak dengan batas memori dan CPU (Linux/macOS) atau Job Object (Windows), sehingga file rusak atau berbahaya tidak bisa menjatuhkan aplikasi.
- Pemasang MCP hanya mengubah entri `herdr-shell`, membuat cadangan sekali, menulis secara atomik, dan menolak file konfigurasi yang tidak bisa dibaca.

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
