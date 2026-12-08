# Herdr Shell — design

Tanggal: 2026-11-26
Status: draft, menunggu approval
Prototipe visual: https://claude.ai/artifact/Y6otKu9Rtr3gc4GGGpf8T7

## Intent

`herdr-app` (GUI resmi) memakai engine sendiri (`herdr-core` / `hc`), terpisah dari server `herdr` TUI. Akibatnya session, space, dan agent di GUI tidak sama dengan yang di TUI.

Herdr Shell adalah GUI desktop yang **tidak punya engine sendiri**. Semua state ada di server `herdr` yang sama dengan TUI. Session yang dibuka di terminal (`herdr --session X`) bisa dilanjutkan di GUI, dan sebaliknya, tanpa migrasi atau sinkronisasi.

Pemakai: satu orang (pemilik mesin), Linux desktop, banyak session paralel berisi agent coding (Claude Code dsb.) dan git worktree.

## Goals

1. **Session tabs (baris atas).** Hanya session yang **dibuka user di GUI**, bukan semua session herdr. Tombol `+ Session` membuka panel dengan dua pilihan:
   - **buka session yang sudah ada**: daftar dari `herdr session list` yang belum terbuka sebagai tab, running atau stopped (stopped → start + attach);
   - **buat session baru**: nama + folder awal.
   `×` di tab menutup tab saja (detach client); session dan agent tetap jalan. Daftar tab yang terbuka diingat antar-restart GUI.
2. **Space di sidebar.** Tidak ada bar space terpisah (user eksplisit tidak mau). Bagian atas sidebar = daftar space session aktif: titik status agent, nama, badge `WT`, deskripsi agent utuh, tombol `+ Space` dan `+ Worktree`. Klik → pindah space. Rename/tutup lewat menu konteks.
3. **Worktree.** Buat / buka / hapus worktree dari GUI; perilaku sama dengan `herdr worktree ...`. Tampilan di sidebar dikelompokkan per repo, memakai field `worktree` di snapshot workspace (`repo_key`, `repo_name`, `repo_root`, `checkout_path`, `is_linked_worktree`):
   ```
   repo-a                 3 worktree
     ● repo-a             (checkout utama, is_linked_worktree=false)
     │ ● feature-1-…  WT      deskripsi utuh
     │ ● feature-2-…  WT
   Space lain                   bukan git
     ● alpha
   ```
   Grup = `repo_key`. Checkout utama di atas, worktree (`is_linked_worktree=true`) menjorok di bawahnya, nama = basename `checkout_path`. Space tanpa field `worktree` masuk grup "Space lain". Buka/tutup lewat parent: klik header grup (nama repo, dengan chevron ▾/▸) → worktree di bawahnya disembunyikan/ditampilkan; checkout utama tetap terlihat saat tertutup, header menampilkan jumlah worktree + "tertutup". Grup "Space lain" juga bisa ditutup (semua isinya disembunyikan). State buka/tutup diingat per session antar-restart. Agent `waiting` di grup yang tertutup tetap muncul di bagian "Agent butuh kamu".
   Skala nyata: session `hs-large` punya 100+ space, ~45 di antaranya worktree `repo-a`. Sidebar butuh collapse per grup dan kotak cari (nama, label, branch) di atas daftar space.
4. **Sidebar, bagian bawah.** Lintas session yang terbuka dan running:
   - agent yang menunggu input (`waiting`/blocked),
   - agent yang sedang jalan (`working`).
   Tiap item menampilkan **deskripsi utuh** (judul terminal agent, `terminal_title_stripped`) plus `session › space`. **Teks di sidebar tidak boleh dipotong**: wrap ke baris berikutnya, tidak ada ellipsis.
5. **Pane area.** Isi space aktif (split pane, terminal, agent) dengan kualitas terminal penuh: warna, mouse, scrollback, program full-screen (vim, Claude Code).
6. **Notifikasi desktop** saat agent berubah ke `waiting` atau selesai (`working` → `idle`), klik notifikasi → fokus ke session/space/pane itu.

7. **Command palette** (`Ctrl+Shift+P`). Cari fuzzy atas semua aksi dan tujuan: pindah session/space/tab/agent, buat space/worktree/tab, split/zoom/tutup pane, terapkan layout, stop session. Hasil teratas = space dan agent yang cocok, lalu aksi.
8. **Seen/unread + navigasi agent.** Agent yang berubah ke `idle`/`done` setelah `working`, atau ke `waiting`, ditandai belum dilihat (titik dengan cincin) di sidebar dan tab sampai pane-nya terlihat di layar ≥1 detik. Sumber: field `seen` di `agent.list` bila server menyediakannya (spike 6), selain itu dilacak GUI per `pane_id` + `state_change_seq` dan disimpan di data app. Shortcut `Ctrl+Shift+]` / `Ctrl+Shift+[` = agent berikutnya/sebelumnya lintas session (urutan: belum dilihat dulu, lalu `waiting`, lalu sisanya); `Ctrl+Shift+A` tetap = `waiting` berikutnya.
9. **Preset layout pane.** Menu "Layout" di klik kanan pane dan di palette: daftar preset bawaan (2 kolom, 1 besar + 2 kecil kanan, 3 kolom, 2×2) dan layout tersimpan. Terapkan = `layout.apply {workspace_id, tab_id, root}`. "Simpan layout ini…" = `layout.export` dari tab aktif, disimpan dengan nama di data app.
10. **Warna space + nama branch.** Warna per repo (`repo_key`) atau per space non-git, dipilih dari 8 warna lewat klik kanan › Warna; tampil sebagai titik/strip kecil di header grup dan item space. Branch: snapshot tidak memuat branch, jadi GUI membaca `git -C <checkout_path> branch --show-current` (cache; refresh saat space difokus dan saat `.git/HEAD` worktree berubah). Ditampilkan di baris kecil item space worktree.

11. **Tab session bisa dilepas ke window sendiri (tear-off).**
    - Lepas: drag tab session keluar dari bar tab, atau klik kanan tab › "Buka di window baru". Window baru berisi tab itu saja, dengan sidebar, bar tab herdr, dan pane sendiri. PTY dan ApiClient session itu **dipindah**, bukan diulang: tidak ada attach ulang dan tidak ada flicker.
    - Gabung: drag tab ke bar tab window lain, atau klik kanan › "Pindah ke window…" (daftar window terbuka).
    - Satu session hanya terbuka di satu window GUI pada satu waktu. `+ Session › buka yang ada` di window lain untuk session yang sudah terbuka = fokus ke window itu.
    - Tiap window punya daftar tab session sendiri. Bagian sidebar "Agent butuh kamu" / "Sedang jalan" tetap lintas semua session di semua window; klik item → fokus window pemiliknya.
    - Notifikasi dan tray dimiliki proses aplikasi (satu); klik notifikasi → window yang memegang session itu.
    - Tutup satu window (bukan window terakhir) = tab-tabnya detach (seperti `×`); window terakhir ditutup = sembunyi ke tray.
    - Susunan window (tab per window, posisi, ukuran, monitor) diingat antar-restart.
    - Implementasi: proses Tauri tunggal, multi-window; registry PTY/ApiClient di backend, window hanya memegang referensi session.

12. **Drag & drop untuk urutan.** Saat drag: item asal redup, garis sisip tampil di posisi tujuan, `Esc` membatalkan. Keyboard alternatif: `Alt+Shift+←/→` (tab) dan `Alt+Shift+↑/↓` (space) memindah item terpilih satu langkah.
    - **Tab session**: urutan milik GUI (herdr tidak punya urutan session), disimpan per window di data app. Drag keluar bar = tear-off (poin 11), ke bar window lain = pindah window.
    - **Space di sidebar**: urutan milik server, jadi TUI ikut berubah.
      - Satu space: `workspace.move {workspace_id, insert_index}`; index dihitung dari urutan global server, bukan posisi visual dalam grup.
      - Satu grup repo (drag header): `workspace.move_block {workspace_ids, before_workspace_id}` dengan semua space di grup itu, sehingga grup pindah utuh.
      - Worktree hanya bisa diurutkan di dalam grup repo-nya; drop ke grup lain ditolak (garis sisip tidak muncul). Checkout utama tetap di atas grupnya.
      - Grup tertutup ikut pindah utuh termasuk isinya yang tersembunyi.
    - **Tab herdr**: `tab.move {tab_id, insert_index}` di bar tab space aktif.
    - Setelah drop, GUI menunggu event (`workspace_moved`, `workspace_reordered`, `tab_moved`) sebagai kebenaran; jika API gagal, item kembali ke posisi semula + pesan singkat.

13. **Lintas OS: Linux, macOS, Windows.** herdr sendiri mendukung ketiganya (Windows native lewat ConPTY; IPC lewat crate `interprocess`: Unix domain socket di Linux/macOS, named pipe di Windows). GUI memakai `interprocess` (local socket, fitur tokio) agar transport sama persis. Aturan lintas OS:
    - Path socket tidak pernah dirakit sendiri: diambil dari kolom socket `herdr session list`. Folder config herdr = kolom directory session `default`; config user = `<folder itu>/config.toml`.
    - Spawn herdr: Linux/macOS lewat login shell (`$SHELL -lic 'exec …'`); Windows langsung `herdr.exe` dengan PATH proses.
    - Cari binary: Linux/macOS `whence -p`/`type -P` di login shell, fallback `~/.local/bin/herdr`; Windows `where.exe herdr`.
    - Shortcut: `Ctrl+Shift+…` di Linux/Windows, `Cmd+Shift+…` di macOS (huruf sama).
    - Notifikasi: Linux `notify-rust` dengan aksi klik; macOS/Windows `tauri-plugin-notification`, klik mengaktifkan app lalu membuka target notifikasi terakhir.
    - Font UI dan terminal dibundel (IBM Plex Sans, JetBrains Mono, lisensi OFL) supaya tampilan sama di semua OS.
    - Bukti: CI GitHub Actions matrix (Ubuntu, macOS, Windows) menjalankan test unit + build debug; test live terhadap herdr nyata dan checklist manual dijalankan di tiap OS sebelum rilis.

14. **Rilis lewat tag GitHub** (`v*` → draft release): Windows installer (NSIS `.exe` + `.msi`) dan portable (`.zip` berisi `.exe`), Linux `.deb` (+ AppImage), macOS `.dmg` untuk Apple Silicon dan Intel. Distribusi gratis: macOS ad-hoc signed (tanpa akun Apple berbayar, tidak di-notarize), Windows tidak ditandatangani; README + `docs/install.md` menjelaskan cara membuka pertama kali (macOS: Privacy & Security › Open Anyway atau `xattr -dr com.apple.quarantine`; Windows: SmartScreen › Run anyway). Signing berbayar tetap bisa diaktifkan lewat secrets.

15. **Pengingat terjadwal dari agent** ("ingatkan aku X jam Y").
    - Agent di pane menjalankan CLI bawaan app: `herdr-shell remind --at <waktu> "<pesan>"` (opsional `--title`). Format waktu: `HH:MM` (hari ini, atau besok bila sudah lewat), ISO lokal `2026-11-27T09:00`, relatif `+30m` / `+2h`. Agent yang menerjemahkan bahasa natural ke format ini. Output CLI: satu baris konfirmasi `Pengingat dijadwalkan <tanggal jam>: <pesan>` (dibaca agent untuk dikonfirmasi ke user).
    - CLI mengambil konteks pane pembuat dari env herdr (`HERDR_WORKSPACE_ID`, `HERDR_TAB_ID`, `HERDR_PANE_ID`) + nama session; klik notifikasi → lompat ke pane itu.
    - Mekanisme: binary app yang sama. Bila GUI sedang jalan, argumen diteruskan ke instance itu (`tauri-plugin-single-instance`); bila tidak, CLI menulis langsung ke `reminders.json` di app data (dengan file lock) lalu keluar.
    - GUI menembakkan notifikasi desktop tepat waktu, juga saat window tersembunyi di tray. GUI tidak jalan saat jamnya → ditembakkan saat GUI berikutnya start, berlabel "Terlewat · <jam>".
    - Notifikasi punya aksi "Tunda 10 menit" dan "Selesai" (Linux lewat aksi notifikasi; macOS/Windows lewat item di GUI).
    - GUI: bagian "Pengingat" di sidebar (di bawah "Sedang jalan") berisi pengingat aktif, urut waktu, teks utuh tanpa potong; klik kanan › Ubah waktu / Hapus. Juga bisa dibuat manual dari command palette.
    - `herdr-shell reminders` mencetak daftar pengingat aktif; `herdr-shell remind --cancel <id>` menghapus.
    - Sekali jalan (tidak berulang) di v1.
    - **MCP bawaan (ringan).** `herdr-shell mcp` = MCP server stdio (crate `rmcp`), di-spawn oleh agent sendiri; tidak ada server jaringan dan tidak jalan terus. Tool:
      - `remind {message, at, title?}` — sama dengan CLI `remind`; balasan berisi id + waktu terjadwal.
      - `list_reminders {}` — pengingat aktif.
      - `cancel_reminder {id}`.
      - `notify {title, body?}` — notifikasi desktop langsung ("kabari aku kalau selesai").
      Proses MCP mewarisi env pane agent, jadi konteks `HERDR_*_ID` ikut terbawa. Penyerahan ke GUI sama dengan CLI (instance jalan → diteruskan; tidak jalan → tulis `reminders.json`; `notify` tanpa GUI → kirim langsung dari proses MCP).
      Pemasangan: menu tray › "Pasang MCP…" membuka dialog pemilihan agent (poin 32); `docs/mcp.md` berisi baris konfigurasi manual.

16. **Memory watcher + scheduler bawaan** (pengganti umum untuk `memguard` / `heavy` / `claude-scheduler` yang sekarang dipakai manual; tujuannya: agent tidak menumpuk kerja paralel sampai PC crash).
    - **Watcher** di backend GUI, sampel tiap 2 s (crate `sysinfo`, jalan di 3 OS): memori tersedia mesin + total RSS pohon proses tiap session herdr (akar = PID pane dari `pane.process_info`). Proses CLI agent yang sedang idle tidak dihitung sebagai beban (pelajaran 2026-11-18). Level dari memori tersedia, default bisa diubah: **OK** ≥ 8 GB, **TIGHT** 6–8 GB, **LOW** 4–6 GB, **CRITICAL** < 4 GB. Tampil di status bar (angka + level berwarna); masuk LOW/CRITICAL → notifikasi desktop.
    - **Gerbang kerja berat** — `herdr-shell heavy [--expect <MB>] -- <perintah>`: menunggu slot lalu menjalankan perintah apa adanya (stdout/stderr/exit code diteruskan). 2 slot; slot pertama jalan pada OK/TIGHT, slot kedua hanya pada OK; dengan `--expect`, jalan hanya bila tersedia ≥ expect + 4 GB. Menunggu → cetak satu baris status tiap 30 s (agar agent tidak mengira macet). Untuk test, build, tsc, install.
    - **Antrian task agent (scheduler)**: task = `{judul, prompt, session, repo/cwd, branch worktree opsional, agent (default claude)}`. Scheduler meluncurkan task berikutnya hanya bila level OK, tersedia ≥ 6 GB, task aktif < 2, dan sudah ≥ 120 s sejak peluncuran terakhir. Peluncuran: `worktree.create` (bila ada branch) atau `workspace.create` → `agent.start {name, kind, pane_id}` → `agent.prompt {target, text}`. Task "aktif" = agentnya `working`/`blocked`; agent yang kembali `idle`/`done` → task selesai, slot dilepas (tanpa perlu `/exit` manual). Semua angka bisa diubah.
    - **CRITICAL** → antrian dijeda, gerbang heavy menahan semua slot baru, notifikasi. Tidak ada proses yang dibunuh otomatis.
    - **Batas tercapai → tanya, bukan diam-diam menunggu.** Saat task antrian atau `heavy` tertahan oleh batas (maks aktif, min tersedia, slot, level), GUI memunculkan notifikasi + dialog: "Batas tercapai: <alasan, contoh: 2 task aktif · tersedia 5,1 GB>. <judul task/perintah> menunggu." dengan pilihan **Tahan dulu** (default; antre sampai aman), **Lanjut sekali ini** (lewati batas untuk item ini saja), **Naikkan batas…** (ubah angka, berlaku seterusnya). Pada level CRITICAL, "Lanjut sekali ini" butuh konfirmasi kedua: "Memori kritis (<n> GB tersisa). PC bisa hang. Tetap jalankan?". Tanpa jawaban → tetap tertahan. **Swap ikut dipertimbangkan**: watcher juga membaca swap kosong (`sysinfo`). Dialog selalu menampilkan "RAM tersedia <a> GB · swap kosong <b> GB". Bila RAM tersedia + swap kosong ≥ kebutuhan (`--expect`, atau min tersedia) + 4 GB, dialog memberi tanda "Masih muat dengan swap (lebih lambat)" dan "Lanjut sekali ini" pada CRITICAL cukup satu konfirmasi. Swap tidak pernah dipakai untuk melewati batas otomatis; selalu keputusan user. Swap kosong < 1 GB → tidak ada tanda itu. Agent yang menunggu lewat `heavy`/`wait_for_capacity` melihat status "menunggu keputusan user" di baris status-nya.
    - **MCP** (`herdr-shell mcp`, tambahan untuk poin 15): `memory_status {}` (level, tersedia, beban per session), `wait_for_capacity {expect_mb, timeout_s ≤ 600}` (blok sampai aman atau timeout), `queue_task {...}`, `list_queue {}`, `cancel_task {id}`. Dengan ini agent mengantrekan sub-task alih-alih menjalankan banyak sekaligus. CLI setara: `herdr-shell queue add|list|cancel`.
    - **GUI**: panel "Antrian" (dari sidebar dan palette): task antre/jalan/selesai dengan judul utuh, tombol Jeda/Lanjut antrian, ubah batas (maks aktif, min tersedia, jarak peluncuran), dan grafik kecil memori 10 menit terakhir.
    - Scheduler dan gerbang heavy dimiliki proses GUI; tanpa GUI, `heavy` jalan dengan aturan sama memakai lock file di app data (tetap aman bila GUI mati).

17. **Sidebar buka/tutup.** Tombol ikon di kiri bar tab session (`aria-expanded`), atau `Ctrl+Shift+B` / `Cmd+Shift+B`. Tertutup: tersisa strip 22 px berisi titik status agent yang butuh perhatian (`blocked`, lalu `working`); klik strip membuka sidebar. Badge "<n> butuh kamu" di bar tab session tetap terlihat saat tertutup. Status buka/tutup dan lebar diingat per window.
18. **Klik kanan item space = menu GUI**: Rename… (`F2`, inline), Warna ▸, Tab baru di space ini (`tab.create`), Tambahkan ke antrian…, Salin path, Buka folder (file manager OS), Pindah ke atas / bawah (`Alt+Shift+↑/↓`), Tutup space (`workspace.close`; konfirmasi bila ada agent `working`), Hapus worktree… (hanya space worktree; konfirmasi berisi path dan peringatan perubahan yang belum di-commit; `worktree.remove`, `force` hanya lewat centang di konfirmasi). Header menu: nama space + branch. Klik kanan header grup repo: Buka/tutup grup, Warna ▸, Worktree baru…, Pindah grup ke atas / bawah.
19. **Ikon: Hugeicons** (set gratis, lisensi MIT): `@hugeicons/core-free-icons` + `@hugeicons/svelte`, gaya stroke rounded, ukuran 16 px di UI padat, 18 px di tombol bar. Tidak memakai emoji atau glyph teks sebagai ikon.

20. **Favorit.** Milik GUI (herdr tidak punya konsep ini), disimpan di data app.
    - **Space favorit**: klik kanan space › "Favoritkan" / "Hapus dari favorit", atau ikon bintang (Hugeicons) yang muncul saat hover item. Bagian **Favorit** di paling atas sidebar, lintas semua session yang terbuka: nama space, `session › space`, titik status agent; klik → pindah tab session + `workspace.focus`. Urutan bisa di-drag (Plan 3). Kunci = nama session + `workspace_id`; space yang ditutup → hilang dari favorit dengan sendirinya. Favorit di session yang sedang tidak terbuka tampil redup; klik membuka session itu dulu.
    - **Kunci favorit** (2026-12-08): space favorit yang belum selesai tidak bisa ditutup/dihapus; lihat `2026-12-08-favorite-lock-design.md`.
    - **Session favorit**: klik kanan tab session › "Favoritkan", atau bintang di panel `+ Session`. Session favorit tampil paling atas di panel `+ Session` dan bisa dibuka otomatis saat app start (opsi per session, default mati).

21. **File explorer + viewer bawaan (baca saja di v1).**
    - **Tata letak kiri → kanan: pane terminal · viewer · pohon file (paling kanan).** Pohon file menempel di tepi kanan window; viewer di antara terminal dan pohon, muncul saat ada file terbuka (tanpa file terbuka hanya pohon yang tampil).
    - **Panel kanan** yang bisa dibuka/tutup (ikon di kanan bar tab session, `Ctrl+Shift+E` / `Cmd+Shift+E`), lebar bisa di-resize dan diingat. Pane terminal menyempit, tidak tertutup.
    - **Header panel**: nama space + path folder dalam **satu baris dipotong di tengah dengan elipsis** (`~/.herdr/…/feature-b-bulk-select-dialog`; bagian akhir selalu terlihat), path lengkap di tooltip. **Klik path = salin** ke clipboard + toast "Path disalin". (Pengecualian dari aturan tanpa-potong, yang berlaku untuk teks sidebar.) Path di header tab viewer mengikuti aturan yang sama.
    - **Pohon file** berakar di folder space aktif (`checkout_path` untuk worktree, selain itu cwd pane agent/fokus); ikut berganti saat space berganti. Menghormati `.gitignore` (crate `ignore`), dengan toggle "tampilkan file tersembunyi/diabaikan". Penanda status git per file (M/A/U, warna). Folder dimuat malas saat dibuka. Kotak cari nama file fuzzy di atas pohon (`Ctrl+Shift+O`).
    - **Viewer** di panel yang sama (tab-tab file terbuka di atasnya):
      - Kode: CodeMirror 6 mode baca-saja (syntax highlight, nomor baris, cari `Ctrl+F`, lompat ke baris); file besar tetap lancar.
      - Markdown: tampil ter-render (markdown-it, tabel, checkbox, blok kode ber-highlight, mermaid), toggle "Render / Sumber"; link relatif antar `.md` membuka file itu di viewer.
      - Gambar (png/jpg/gif/webp/svg) tampil sebagai preview; file biner lain → info ukuran + "Buka dengan aplikasi lain".
      - **Split view**: viewer bisa dibagi 2 grup (kiri/kanan, atau atas/bawah lewat menu), masing-masing dengan tab file sendiri. Pemicu: tombol split di bar tab viewer, klik kanan tab › "Buka di sisi lain", drag tab ke tepi viewer, `Ctrl+\` / `Cmd+\`. File yang sama boleh terbuka di dua grup (posisi scroll terpisah; contoh: Render di kiri, Sumber di kanan). Pohon file membuka file di grup yang terakhir aktif. `Alt+K` dan mention bekerja dari grup mana pun. Maksimal 2 grup di v1; rasio bisa di-drag dan diingat per window.
      - File > 5 MB: hanya 5 MB pertama + pemberitahuan.
      - Reload otomatis saat file berubah di disk (crate `notify`), posisi scroll dipertahankan — cocok untuk membaca file yang sedang ditulis agent.
    - **Dari terminal**: path di output pane (`src/a.ts:42`, `docs/x.md`) bisa di-Ctrl+klik → dibuka di viewer pada baris itu (link provider xterm.js, path relatif terhadap cwd pane). Karena pane digambar TUI, deteksi memakai teks baris di bawah kursor dari buffer xterm GUI.
    - Aksi file (klik kanan di pohon/tab viewer): Salin path, Salin path relatif, Buka di editor eksternal (`$VISUAL`/`$EDITOR` atau aplikasi default OS), Tampilkan di file manager, Kirim path ke pane fokus (mengetik path ke terminal agent).
    - **Pilih baris/blok → mention ke pane.**
      - Kode: klik nomor baris memilih satu baris, Shift+klik memperluas rentang, drag di gutter memilih rentang; seleksi teks biasa juga dihitung per baris.
      - Markdown (mode Render): hover blok (paragraf, list, tabel, blok kode, heading) menampilkan tombol kecil "Mention" di margin kiri; blok dipetakan ke baris sumbernya (`token.map` markdown-it), jadi rujukannya tetap ke baris file.
      - **Alur utama: blok → `Alt+K` → ketik detail → `Enter`.** `Alt+K` (saat fokus di viewer, semua OS) membuka popover di dekat seleksi berisi referensi (`src/lib/grouping.ts:42-46`), kotak teks "Detail…" yang langsung fokus, dan tujuan = **pane terakhir yang kamu aktifkan** (dilacak GUI dari fokus/klik/ketik user di pane mana pun, lintas tab dan space; nama pane + status tampil di header popover, bisa diganti lewat dropdown atau `Tab`).
      - **Tanpa seleksi**, `Alt+K` me-mention **seluruh file** (referensi = path relatif saja, tanpa nomor baris). Berlaku juga saat fokus di pohon file: `Alt+K` pada item yang disorot me-mention file/folder itu.
      - `Enter` = kirim lalu submit: ke pane diketik `<referensi> <detail>` lalu Enter, sehingga agent langsung memproses. `Shift+Enter` = baris baru di detail. `Alt+Enter` = sisipkan tanpa submit (fokus pindah ke pane untuk diedit dulu). `Esc` = batal. Detail kosong + `Enter` = hanya referensi, tanpa submit.
      - Opsi "Sertakan isi baris" (checkbox di popover, diingat) menambahkan isi baris dalam blok kode berpagar setelah referensi; teks dikirim sebagai bracketed paste agar baris baru tidak tereksekusi satu per satu.
      - Setelah terkirim: toast kecil "Terkirim ke <pane>" dengan tombol "Buka pane"; fokus tetap di viewer supaya bisa lanjut memilih blok lain.
      - Format referensi bisa diubah di pengaturan (`path:awal-akhir` default; alternatif `@path` untuk agent yang memakai sintaks mention).
      - Baris yang sudah dikirim diberi tanda tipis di gutter selama tab file terbuka.
 (viewer sengaja baca-saja; edit lewat agent atau editor eksternal).

22. **Status agent per space terlihat sekilas** (dipakai di item space, favorit, tab herdr, strip sidebar tertutup). Sumber: `workspace.agent_status` (agregat herdr per space) dan `pane.agent_status`:
    | Status | Tanda | Arti |
    |---|---|---|
    | `working` | titik biru berdenyut pelan (mati bila `prefers-reduced-motion`) | agent sedang bekerja |
    | `blocked` | titik kuning + teks item tebal | agent menunggu kamu |
    | `done` | titik hijau dengan cincin (sampai dilihat, lihat poin 8) | selesai, belum dilihat |
    | `idle` | titik hijau | agent ada, diam |
    | `unknown` / tanpa agent | lingkaran abu-abu kosong | tidak ada agent di space ini |
    Warna tidak berdiri sendiri: bentuk (penuh / cincin / kosong / berdenyut) ikut membedakan; tooltip item menyebut status dalam kata ("Agent bekerja", "Menunggu kamu", …). Filter cepat di atas daftar space: "Semua · Aktif · Butuh kamu".

23. **Tukar sisi layout (cermin kiri ↔ kanan).**
    - Default: `daftar space (sidebar) · pane terminal · viewer · pohon file`.
    - Ditukar: `pohon file · viewer · pane terminal · daftar space`. Pohon file dan daftar space selalu menempel di tepi luar window; viewer selalu di antara pohon file dan terminal.
    - Pemicu: tombol di menu tray/pengaturan "Tukar sisi", command palette "Tukar sisi layout", shortcut `Ctrl+Shift+L` / `Cmd+Shift+L`. Disimpan per window. Tombol buka/tutup sidebar dan explorer di bar tab session ikut pindah ke sisi panelnya masing-masing; strip sidebar tertutup (poin 17) ikut di sisi barunya.
24. **Viewer tabel: CSV dan Excel (fase tambahan setelah Plan 2b, permintaan user 2026-11-26).** Tetap baca saja.
    - Format: `.csv`, `.tsv` (pemisah ditebak: `,` `;` `\t` `|`, encoding UTF-8 dengan BOM / fallback Latin-1), `.xlsx`, `.xlsm`, `.xls`, `.ods`.
    - Backend Rust membaca (call saya: crate `csv` + `calamine`, bukan parser JS — file besar tidak masuk webview utuh). Perintah membaca jendela baris (`offset`, `limit`) per sheet, cek root sama dengan `fsRead`. Batas: file > 50 MB ditolak dengan pesan; sheet dibaca bertahap.
    - Grid virtual buatan sendiri (tanpa lib berat): header kolom huruf (A, B, C…) + nomor baris lengket, toggle "Baris pertama = header" (default nyala untuk CSV), lebar kolom bisa ditarik, tab sheet di bawah (Excel), sel tanggal ditampilkan ISO, sel rumus menampilkan nilai tersimpan dan rumusnya di bar status saat sel dipilih.
    - Seleksi sel / rentang (klik, Shift+klik, drag), `Ctrl+C` menyalin sebagai TSV, `Ctrl+F` cari teks di sheet aktif, urut per kolom (hanya tampilan, file tidak berubah).
    - Mention (poin 21, `Alt+K`): rentang terpilih dikirim sebagai `path` + rentang (`data.csv baris 3–10`, `laporan.xlsx Sheet1!A2:C10`); tanpa seleksi = file utuh. Popover detail menampilkan pratinjau isi rentang.
    - Tombol "Lihat mentah" untuk CSV membuka viewer kode biasa. Reload otomatis saat file berubah (poin 21).
    - **Performa (permintaan user 2026-11-27):** grid virtual di **dua sumbu** — hanya baris dan kolom yang terlihat (+ overscan kecil) ada di DOM, tinggi baris tetap. Backend melayani halaman (`offset`/`limit` baris + rentang kolom); frontend menyimpan paling banyak 20 halaman (LRU). Sheet tidak pernah dimuat utuh ke webview; urut dan cari dijalankan di Rust dan mengembalikan nomor baris/halaman, bukan seluruh data. Excel: `calamine` memuat satu sheet ke memori (batas file 50 MB), sheet hasil parse disimpan di Rust (LRU satu sheet), bukan di JS. Target: CSV 1.000.000 baris dan xlsx 200 kolom di-scroll tanpa patah; jumlah node DOM grid < 3.000; ambil satu halaman < 50 ms (build release).
25. **Chrome pane hybrid (Plan 3, keputusan user 2026-11-26).** Isi terminal tetap digambar client herdr asli (herdr 0.8 tidak punya stream output per pane, hanya `pane.read` snapshot). GUI menggambar bagian luar pane: border + header per pane (nama, status agent, tombol split/zoom/tutup), pemisah antar-pane yang bisa ditarik (`pane.resize`), drag pane untuk tukar posisi (`pane.swap`).

26. **Salin ID pane / space untuk agent (permintaan user 2026-11-27).** Supaya user bisa menyuruh agent membaca atau bicara ke space/pane lain.
    - Klik kanan pane, item space di sidebar, dan tab herdr: **Salin ID pane** (`w2:p3`), **Salin ID space** (`w2`), tab herdr juga **Salin ID tab** (`w2:t1`), dan **Salin referensi untuk agent ▸ Baca saja / Bisa kirim**. Command palette: "Salin ID pane", "Salin ID space", "Salin referensi untuk agent (baca saja)", "Salin referensi untuk agent (bisa kirim)" — untuk pane fokus / space aktif. Toast "ID disalin: <id>" / "Referensi agent disalin".
    - **Referensi untuk agent** = blok teks pendek dua bahasa (Indonesia/Inggris): nama session, id + label space/tab/pane, nama/jenis agent, folder (cwd), lalu perintah CLI `herdr` yang siap dijalankan. Session dipilih lewat env `HERDR_SOCKET_PATH=<socket session>` di depan tiap perintah (socket dari `herdr session list`), jadi berlaku juga dari pane di session lain.
      - **Baca saja**: `herdr workspace get <space>`, `herdr pane list --workspace <space>`, `herdr pane read <pane> --source recent-unwrapped --lines 120`; untuk pane agent juga `herdr agent get <pane>` dan `herdr agent read <pane> --source recent-unwrapped --lines 120`. Teks menyatakan "jangan kirim input".
      - **Bisa kirim**: ditambah `herdr agent prompt <pane> '<pesan>' --wait --timeout 120000` (pane agent) atau `herdr pane run <pane> '<perintah>'` (shell biasa).
      - Referensi space mencantumkan semua pane di space itu (maks 12, sisanya disebut jumlahnya).
    - Popover mention (`Alt+K`, poin 21): tombol kecil salin ID pane tujuan di header.
    - Clipboard lewat plugin clipboard yang sudah ada. Label dari herdr disanitasi (tanpa karakter kontrol, satu baris).

27. **Pusat notifikasi di app (permintaan user 2026-11-27).**
    - Tombol lonceng (Hugeicons) di bar tab session, ikut sisi saat layout dicermin (poin 23), dengan badge jumlah belum dibaca.
    - Panel dropdown berisi riwayat semua yang pernah dinotifikasikan app: agent selesai / menunggu kamu (sumber sama dengan notifikasi desktop, sudah di-dedup dan mengikuti aturan suppress — event herdr yang diputar ulang tidak menambah entri), pengingat (tepat waktu / terlewat), peringatan memori, "Batas tercapai", task antrian selesai / gagal, pesan `notify` dari MCP/CLI.
    - Tiap entri: ikon, judul, isi, `session › space`, waktu relatif ("baru saja", "5 mnt lalu", "2 jam lalu", "kemarin", "27 Nov"). Klik = fokus ke target (sama dengan klik notifikasi desktop); entri tanpa target hanya menandai dibaca.
    - Belum dibaca sampai tampil di panel yang terbuka. Tombol "Tandai semua dibaca" dan "Hapus semua". Command palette: "Buka notifikasi".
    - Disimpan di data app: 200 entri terakhir (`notifications.json`, berversi; rusak → kosong). Ringan: tanpa polling, entri ditambah saat notifikasi dikirim.
28. **Kecilkan terminal saat membaca file (permintaan user 2026-11-27).**
    - Hanya tersedia saat ada tab viewer terbuka. Pemicu: tombol di bar tab viewer ("Kecilkan terminal" / "Tampilkan terminal"), `Ctrl+Shift+M` / `Cmd+Shift+M`, command palette. Menutup tab viewer terakhir mengembalikan terminal otomatis.
    - Terminal yang dikecilkan menjadi strip tipis di sisinya (seperti strip sidebar tertutup, poin 17) berisi nama space aktif + titik status agent; klik strip mengembalikan. Viewer (+ pohon file) memakai ruang yang tersisa. Ikut urutan panel saat layout dicermin (poin 23).
    - **Wajib:** client xterm/herdr tetap ter-mount (tanpa remount, tanpa restart PTY) dan **tidak mengirim resize** ke PTY herdr selama dikecilkan (koordinat layout herdr mengikuti client yang terakhir resize; mengecil akan me-reflow TUI user). Saat dikembalikan: fit sekali. Fokus pindah ke viewer saat mengecilkan, kembali ke terminal saat mengembalikan.
    - Disimpan per window di preferensi. Tujuan mention `Alt+K` tetap pane terakhir yang aktif walau terminal dikecilkan.
29. **Pilih banyak space dan urutkan grup di sidebar (permintaan user 2026-11-27).**
    - Pilih seperti file manager, langsung di item space (tanpa checkbox, tanpa tombol mode pilih): `Ctrl+klik` (`Cmd+klik` di macOS) menambah/membuang item dari pilihan; `Shift+klik` memilih rentang dari anchor terakhir (dalam grup yang sama); klik biasa = pindah space seperti biasa dan mengosongkan pilihan; `Esc` mengosongkan pilihan. Keyboard: `Shift+↑/↓` memperluas pilihan, `Ctrl+Space` menandai item yang difokus, `Alt+Shift+↑/↓` memindah blok terpilih satu langkah (tanpa pilihan: item yang difokus, poin 12). Pilihan hanya dalam satu grup.
    - Latar berbeda lewat token tema: hover, aktif (space sekarang), terpilih, terpilih+aktif; titik status agent tetap terbaca di semua latar. Item memakai `aria-selected`, daftar memakai `aria-multiselectable`.
    - Header grup (grup repo dan "Space lain") punya satu tombol ikon "Urutkan"; saat ada yang terpilih di grup itu, header menampilkan "N dipilih" + tombol kecil "×" untuk mengosongkan. Tombol header tidak membuka/menutup grup.
    - Klik kanan item terpilih = menu massal: "Tutup N space" (konfirmasi berisi nama-nama, peringatan bila ada agent `working`; ditutup berurutan, berhenti di error pertama), "Hapus N worktree…" (hanya bila semua worktree tertaut; konfirmasi menandai yang punya perubahan belum di-commit), "Favoritkan" / "Hapus dari favorit", "Warna" ▸ (palet + "Tanpa warna"), "Salin ID" (satu ID per baris), "Salin referensi untuk agent" (gabungan, poin 26), "Pindah ke atas grup", "Pindah ke bawah grup", "Pindah sebelum" ▸. Klik kanan item yang tidak terpilih mengosongkan pilihan dan membuka menu biasa (poin 18).
    - Urutan = urutan server (poin 12): `workspace.move_block {workspace_ids, before_workspace_id}` (null = paling akhir) untuk blok, `workspace.move {workspace_id, insert_index}` untuk satu item; indeks dihitung dari urutan global server. Tanpa reorder optimistis; tampilan mengikuti snapshot/event herdr. Checkout utama tetap pertama di grup repo; tidak ada opsi "sebelum checkout utama". Pindah hanya aktif bila urutan grup "Urutan herdr" (selain itu nonaktif dengan keterangan "Ubah urutan ke 'Urutan herdr' dulu").
    - "Urutkan" (hanya tampilan GUI, tidak pernah mengubah urutan herdr): "Urutan herdr" (bawaan), "Nama A–Z", "Aktivitas terakhir" (perubahan status / fokus terbaru dulu; dicatat GUI selama app jalan), "Status" (butuh kamu → sedang jalan → selesai belum dilihat → lainnya). Stabil; seri tetap urutan herdr. Pilihan disimpan per session dan grup (longgar saat dibaca). Ringan: hitungan turunan, tanpa polling.
30. **Path di output terminal bisa diklik ke viewer / explorer bawaan (permintaan user 2026-11-27).** Kalau agent (Claude Code dll.) menyebut file atau folder, Ctrl+klik (Cmd+klik di macOS) membukanya di app, bukan di aplikasi OS.
    - Dikenali: path biasa, `@src/a.ts`, `Read(…)` / `Update(…)` / `Write(…)` / `Edit(…)`, `● src/a.ts`, `` `src/a.ts` ``, link markdown `[x](src/a.ts)`, `file://` absolut, "Wrote N lines to <path>" / "Read N lines from <path>", dengan posisi `:12`, `:12:5`, `:12-20`, `#L12`, `#L12-L20`, ` line 12`. Tanda baca di ujung (`.,;:)]'"`) bukan bagian path.
    - File → viewer (rentang baris dipilih di CodeView) dan disorot di pohon file; folder → explorer dibuka (dimuat bila belum), pohon dibuka sampai folder itu, dipilih dan di-scroll ke situ.
    - Path relatif: cwd pane di bawah pointer dulu, lalu root space; nama file tanpa folder hanya terhadap cwd pane. Path absolut hanya bila di dalam root space (cek root kanonis yang sama dengan `fs_read`). Di luar root → toast "File di luar folder space".
    - **Link OSC 8** (Claude Code mencetak link file begini): `file://` lewat jalur yang sama; `http(s)://` lewat `openExternal` yang sudah dijaga; skema lain ditolak ("Link tidak didukung"). Ctrl+klik pada link tidak diteruskan ke herdr / program di pane. Webview utama menolak navigasi keluar dari app dan semua permintaan jendela baru, jadi tidak ada jalan URI file sampai ke opener OS.
    - Tooltip saat Ctrl/Cmd ditahan: "Buka di viewer" / "Tampilkan di explorer" + path absolut (hanya bila di dalam root). Ringan: hanya baris yang di-hover yang dipindai, hasil baris terakhir di-cache; regex linear.
31. **Zoom global dan zoom viewer independen (permintaan user 2026-11-27).**
    - `Ctrl`/`Cmd` + `=` (`+`), `-`, `0` dan `Ctrl`/`Cmd` + roda mouse. Langkah: 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200 %. Kombinasi ini diklaim GUI: TUI di terminal tidak menerimanya.
    - Fokus/pointer di luar area viewer: zoom global: chrome (bar tab, sidebar, pohon file, bar status) diskalakan dengan properti CSS `zoom` (`--ui-scale`) dan terminal lewat `fontSize` xterm (lebar sel dibulatkan ke piksel utuh). Zoom halaman webview tidak dipakai: WebKit tidak mengubah `devicePixelRatio`, kanvas xterm akan membesar kabur. Di dalam area viewer: hanya zoom viewer (variabel CSS `--viewer-zoom` di area viewer; CodeMirror, Markdown, gambar memakainya, TableView memakainya setelah digabung).
    - Terminal: satu re-fit ber-debounce (150 ms) per perubahan zoom, lewat gerbang `canFit` yang sama dengan poin 28 — tidak pernah mengirim resize saat dikecilkan.
    - Indikator: pil sesaat "Zoom 110%" dan item bar status saat ≠ 100 % (klik = reset). Command palette: "Perbesar", "Perkecil", "Reset zoom", "Perbesar viewer", "Perkecil viewer", "Reset zoom viewer"; menu konteks tab viewer: "Reset zoom viewer".
    - Disimpan terpisah (`uiZoom`, `viewerZoom`, f32 dijepit ke 0.5-2.0, tidak finite → 1.0).
32. **Pasang MCP ke agent mana saja (permintaan user 2026-11-27).**
    - Item tray "Pasang MCP…" (dan command palette "Pasang MCP ke agent…") membuka window utama lalu dialog "Pasang MCP Herdr Shell". Dialog hanya di-mount selama terbuka.
    - Saat dibuka, backend mendeteksi agent yang didukung (`mcp_agents_detect`, di thread blocking, total ≤ 5 detik, tiap probe ≤ 2 detik). Tiap baris: checkbox, nama agent, status "Terpasang" / "Belum" / "Tidak ditemukan" (CLI tidak ada di PATH login dan folder konfigurasinya tidak ada) / "Perlu manual", dan satu baris detail (path konfigurasi atau perintah yang dipakai). Checkbox awal = keadaan sekarang; nonaktif untuk "Tidak ditemukan" dan "Perlu manual".
    - "Terapkan" memasang yang dicentang tapi belum terpasang dan mencopot yang tidak dicentang tapi terpasang; hasil per baris ("Berhasil" atau teks error); dialog tetap terbuka bila ada error. "Batal" menutup. Baris manual punya "Salin konfigurasi" (cuplikan JSON/TOML dengan path perintah yang benar).
    - Agent: Claude Code (`claude mcp add --scope user`, hapus dulu sebelum pasang ulang), Codex (`codex mcp add/remove`), Gemini CLI (`~/.gemini/settings.json`), opencode (`~/.config/opencode/opencode.json`, `mcp.herdr-shell` tipe `local`), Cursor (`~/.cursor/mcp.json`); agent lain yang dikenal herdr = "Perlu manual". Tabel agent berbasis data (satu entri per agent).
    - Keamanan: CLI agent diutamakan; edit file hanya entri `herdr-shell` (sisanya, termasuk komentar TOML, tetap), file yang gagal di-parse tidak disentuh ("Konfigurasi tidak bisa dibaca — ubah manual"), salinan `<file>.herdr-shell.bak` sekali per penerapan, tulis atomik (tmp + rename), symlink yang keluar dari home ditolak. Perintah dijalankan tanpa shell (argv) dengan PATH login shell, tanpa jendela di Windows, dengan batas waktu. Path perintah dari pemilih yang sama (`herdr-shell-cli` di samping app; aturan AppImage).
33. **Opsi mode render Linux dan dialog Pengaturan (permintaan user 2026-11-27).** Workaround env WebKitGTK tetap tersedia karena sistem lain bisa membutuhkannya.
    - Pref `renderMode` (hanya Linux, longgar: nilai tak dikenal = bawaan): `default`, `no-dmabuf` (`WEBKIT_DISABLE_DMABUF_RENDERER=1`), `cpu` (`WEBKIT_SKIA_ENABLE_CPU_RENDERING=1`), `no-compositing` (`WEBKIT_DISABLE_COMPOSITING_MODE=1`). Dibaca langsung dari `state.json` di awal `main` sebelum Tauri/WebKit jalan; variabel yang sudah diset user tidak pernah ditimpa; tidak ada efek di macOS/Windows.
    - Dialog "Pengaturan" (lazy, ikon gigi di bar tab tepat sebelum tombol panel file sehingga tombol itu tetap di ujung, mengikuti sisi mirror; palette "Buka pengaturan", tray "Pengaturan…"): Tampilan (di semua OS: "Zoom antarmuka" dan "Zoom viewer" dari poin 31 dengan perkecil / persen / perbesar / "Reset"; hanya Linux: mode render + banner "Mulai ulang Herdr Shell untuk menerapkan" dengan tombol "Mulai ulang"; session/agent tetap berjalan), Umum (Jalankan saat login), Agent & MCP ("Pasang MCP ke agent…" menutup Pengaturan dan membuka dialog poin 32), Batas memori (LimitsForm). Dialog mengikuti zoom global seperti overlay lain. Submenu tray "Mode render (Linux)" untuk akses cepat.
34. **"Sedang jalan" per session dan antrian system-wide yang disensor (permintaan user 2026-11-27).** Antrian (`queue.json`) dipakai bersama oleh semua session dan semua jendela, jadi isinya milik sesi lain tidak boleh terbaca.
    - "Sedang jalan" di sidebar hanya menampilkan agent session tab aktif (store turunan `activeWorkingAgents`; baris tanpa awalan session). `workingAgents` semua session tetap untuk rel sidebar tertutup; "Agent butuh kamu" tetap lintas session.
    - Task "milik sendiri" = `spec.session` sama dengan tab aktif; tanpa tab aktif semua task dianggap milik sesi lain. Task sendiri tampil seperti biasa, posisi antre tetap global dengan `(N dari sesi lain di depan)`, teks tunggu `menunggu slot n/m` menghitung semua task jalan.
    - Task sesi lain hanya muncul sebagai satu baris ringkas redup per grup: `N jalan dari sesi lain`, `N dari sesi lain menunggu`; yang selesai disembunyikan; tanpa aksi. Tidak ada judul, prompt, tempat, nama session, branch, agent, atau pane.
    - Badge sidebar "Antrian": `N antre` / `N jalan` milik sendiri; bila tidak ada tetapi sesi lain sibuk, `N sesi lain` (jumlah session lain yang punya task antre/jalan, redup). `dijeda` tetap.
    - Beban memori: session aktif dengan namanya, sisanya dijumlah menjadi `Sesi lain`. Pemegang slot heavy yang menyebut judul, folder, atau nama session lain tampil `task sesi lain`.
    - Revisi: "Agent butuh kamu" juga hanya session aktif (pusat notifikasi, notifikasi OS, tray, dan urutan space tetap lintas session). Holder slot heavy mencatat `HERDR_SESSION` pemanggil (baris ketiga file holder, opsional; file lama = tidak diketahui); perintah hanya tampil bila session sama dengan tab aktif, selain itu `dipakai sesi lain`. Tooltip memori mengikuti aturan beban memori. Ringkasan sesi lain (baris antrian, slot, `Sesi lain`, badge `N sesi lain`, `N butuh kamu di sesi lain`, `N jalan di sesi lain`) adalah tombol: satu sesi langsung berpindah tab, beberapa membuka menu nama sesi.

## Nanti (bukan v1)

- Cari teks di scrollback pane (isi pane milik TUI; kandidat: copy mode herdr atau cari di `pane.read recent`).
- (Drag pane untuk tukar posisi dipindah ke poin 25, Plan 3.)

## Non-goals

- Engine, penyimpanan state, atau protokol sendiri.
- Menggantikan TUI. TUI di terminal biasa tetap jalan dan setara.
- Remote/SSH session (`herdr --remote`) di versi pertama.
- Plugin herdr, theme editor, keybinding editor.
- Fitur khusus engine `herdr-core` yang tidak ada di server herdr: pane melayang/pinned overlay, banyak mesin, "keep" terminal.

## Anti-goals (gagal walau "jalan")

- Session di GUI dan TUI berbeda isi atau saling menimpa.
- Menutup GUI mematikan session atau agent.
- Teks sidebar terpotong.
- Pane terasa lebih lambat/patah dibanding TUI di terminal biasa.
- Harus mengubah `~/.config/herdr/config.toml` milik TUI agar GUI jalan.

## Fakta herdr yang jadi dasar (diverifikasi di mesin ini, herdr 0.8.0, protocol 19)

- Session: `herdr session list` → nama, status (`running`/`stopped`), directory, socket. Socket API per session: `~/.config/herdr/sessions/<nama>/herdr.sock` (session `default`: `~/.config/herdr/herdr.sock`). Ada juga `herdr-client.sock` untuk client TUI (protokol internal, tidak dipakai langsung).
- Start session: `herdr --session <nama>` (nama baru = session baru). Stop: `herdr session stop <nama>`.
- Catatan: di shell user, `herdr` adalah fungsi zsh. GUI harus memanggil binary langsung (`~/.local/bin/herdr`, cari via PATH tanpa shell function).
- Socket API (JSON request/response + subscription), skema: `herdr api schema --json`. Yang dipakai:
  - `session.snapshot` — workspaces, tabs, panes, agents (`agent_status`, `terminal_title_stripped`, `cwd`, dst.).
  - `events.subscribe` — `workspace_*`, `tab_*`, `pane_*`, `pane_agent_status_changed`, `layout_updated`, `worktree_*`.
  - `workspace.create {cwd,label,focus}`, `workspace.focus`, `workspace.rename`, `workspace.close`, `workspace.move`.
  - `worktree.create {branch,base,path,cwd,label,focus,workspace_id}`, `worktree.open`, `worktree.list`, `worktree.remove {workspace_id,force}`.
  - `pane.layout`, `pane.split`, `pane.close`, `pane.focus`, `pane.resize`, `pane.read {format: ansi}`, `pane.send_input`, event `pane_output_changed {revision}`.
- **Tidak ada stream byte per-pane yang publik.** Stream terminal asli hanya ada di protokol client internal dan berisi seluruh session yang sudah dirender.
- **Label workspace dari server sudah terpotong** (contoh: `"TASK-4 Dragging (moving position) option in Systm List…"`). Untuk deskripsi utuh, sumbernya `agents[].terminal_title_stripped` atau `panes[]`; jika hanya label terpotong yang tersedia, tampilkan apa adanya dan cek spike 4.
- Config TUI punya `ui.sidebar_start_collapsed` dan `ui.sidebar_collapsed_mode = "hidden"`; binary mengenal env `HERDR_CONFIG_PATH`.

## Approaches yang dipertimbangkan

| | Pendekatan | Untung | Rugi |
|---|---|---|---|
| A | **Pane digambar client TUI.** GUI pegang session tabs, space tabs, sidebar, notifikasi lewat socket API. Area kanan = emulator terminal yang menjalankan client `herdr --session X` dengan sidebar TUI disembunyikan. | Kualitas terminal identik TUI; cepat dibuat; nol reverse-engineering. | Split pane digambar TUI (bukan widget native); dua sumber input (klik GUI + keybinding TUI) harus tetap konsisten — aman karena keduanya ke server yang sama. |
| B | **Pane native penuh.** GUI menggambar split dari `pane.layout`, isi tiap pane dari `pane.read ansi` setiap `pane_output_changed`, input via `pane.send_input`. | Kontrol tampilan penuh. | Pada dasarnya polling snapshot: latency, mouse/selection/scrollback dibuat sendiri; ukuran PTY tanpa client terattach belum jelas. |
| C | Reverse-engineer protokol client internal / fork `herdr-app`. | — | Source tidak publik; rusak tiap update herdr. Ditolak. |

**Dipilih: A sebagai fondasi, B sebagai mode eksperimen** (keputusan user, mengikuti saran). B hanya dibangun setelah spike membuktikan latency dan ukuran PTY layak; sampai saat itu tidak ada di build utama.

Stack: **Tauri 2 + xterm.js** (keputusan diserahkan ke saya, user setuju). Alasan: PTY dan socket Unix ditangani di Rust (`portable-pty`, `tokio`), UI web cepat dibangun, binary kecil. Alternatif Electron + node-pty ditolak karena lebih berat; Rust native (GPUI/egui) ditolak karena butuh emulator terminal sendiri.

## Desain

### Komponen

```
┌──────────────── Herdr Shell (Tauri) ────────────────┐
│ Frontend (web)                                       │
│  SessionTabs · Sidebar(space+agent) · PaneHost(xterm)│
│            ▲ events / commands (Tauri IPC)           │
│ Backend (Rust)                                       │
│  SessionRegistry  ── herdr session list      │
│  ApiClient[n]     ── <session>/herdr.sock (1/session)│
│  PtyHost[n]       ── herdr --session <nama> (PTY)    │
│  Notifier         ── notifikasi desktop (libnotify)  │
└──────────────────────────────────────────────────────┘
```

- **SessionRegistry**: semua session herdr, diambil dengan `session list` hanya saat app start dan saat panel `+ Session` dibuka (tanpa polling; file socket session yang stopped tetap ada di disk, jadi watch folder tidak bisa membedakan running/stopped) plus daftar tab yang terbuka di GUI (disimpan di direktori data app). Panel `+ Session` = semua session dikurangi yang sudah jadi tab.
- **ApiClient** (per session running): satu koneksi ke `herdr.sock`; ambil `session.snapshot`, lalu `events.subscribe` semua event yang relevan; terapkan event ke model state di backend; kirim diff/state ke frontend. Reconnect dengan backoff jika socket hilang (session di-stop dari TUI → tab jadi `stopped`).
- **PtyHost** (per session yang tabnya pernah dibuka): PTY yang menjalankan `herdr --session <nama>` dengan env `HERDR_CONFIG_PATH=<config GUI>`. Byte PTY ↔ xterm.js. Resize xterm → resize PTY. PTY tetap hidup saat pindah tab besar (xterm disembunyikan, tidak dihancurkan). Session yang belum pernah dibuka tidak punya PTY.
- **Config GUI**: salinan `~/.config/herdr/config.toml` yang di-generate ke direktori data app, dengan override `ui.sidebar_start_collapsed = true` dan `ui.sidebar_collapsed_mode = "hidden"`. Disalin ulang saat file asli berubah. Config TUI asli tidak disentuh.
- **Notifier**: dengar `pane_agent_status_changed` dari semua ApiClient; kirim notifikasi saat → `waiting`/blocked, dan saat `working` → `idle`. Klik → aktifkan tab session, `workspace.focus`, `pane.focus`. Tidak kirim notifikasi untuk pane yang sedang terlihat dan window GUI sedang fokus.

### Alur utama

- **Buka GUI**: pulihkan daftar tab session yang terbuka terakhir kali (state app) → render (running hijau, stopped abu-abu). Tab aktif = yang terakhir dipakai. Belum ada tab sama sekali → langsung tampil panel `+ Session`.
- **Klik tab session running**: pastikan ApiClient + PtyHost ada → tampilkan xterm-nya + daftar space dari snapshot.
- **Klik tab session stopped**: panel "Start dan attach" → spawn PtyHost (ini men-start server) → tunggu `herdr.sock` siap (retry `ping`) → ApiClient.
- **+ Session › buka yang ada**: pilih dari session yang belum jadi tab → jadi tab baru dan aktif (running → attach, stopped → panel start).
- **+ Session › buat baru**: form nama + folder (default: folder session aktif). Validasi nama (unik terhadap semua session herdr, `[a-z0-9-]`). Spawn PtyHost dengan cwd folder itu.
- **× di tab session**: kill PtyHost dan ApiClient session itu, hapus dari daftar tab. Tidak men-stop server.
- **Klik space di sidebar**: `workspace.focus` → client TUI di PTY ikut pindah (event `workspace_focused` memperbarui sorotan di sidebar). Pindah space lewat keybinding TUI juga memperbarui sidebar lewat event yang sama.
- **+ Space**: `workspace.create {cwd: cwd space aktif, focus: true}`.
- **+ Worktree**: form branch (+ base opsional) → `worktree.create {branch, base, workspace_id, focus: true}`. Hapus worktree: konfirmasi di GUI → `worktree.remove`.
- **Rename/close space**: menu konteks di item space sidebar → `workspace.rename` / `workspace.close` (close minta konfirmasi bila ada agent `working`).
- **Stop session**: menu konteks tab session → konfirmasi → `herdr session stop <nama>`.
- **Tutup window GUI** (keputusan user): aplikasi sembunyi ke tray, bukan keluar. ApiClient dan PTY tetap hidup, notifikasi tetap jalan. Menu tray: "Buka", "Keluar". **Keluar** = kill semua PTY client (detach), server dan agent tetap hidup. Opsi autostart saat login (default mati).
- **TUI dan GUI pada session yang sama** (keputusan user): boleh berbagi state. Fokus space/pane dan ukuran pane boleh ikut client mana pun yang terakhir aktif; tidak perlu tampilan independen per client. Spike 2 dan 3 hanya memastikan perilakunya tidak rusak (tidak crash, tidak flicker terus-menerus).

### Tampilan

Sesuai prototipe:
- Baris atas: session tabs yang terbuka (titik status, nama, jumlah space, `×`) + `+ Session`. Tidak ada baris kedua.
- Kiri: sidebar 250 px, bisa di-resize, minimum 200 px.
  - Atas: space session aktif (titik status agent, nama, `WT`, deskripsi utuh) + `+ Space` / `+ Worktree`.
  - Bawah: "Agent butuh kamu" dan "Sedang jalan" lintas session; item = deskripsi utuh + baris kecil `session › space`. Klik → lompat ke pane itu.
  - Semua teks wrap (`overflow-wrap: anywhere`), tanpa ellipsis.
- Di atas area pane: **bar tab herdr** milik space aktif (hierarki herdr: session → space → tab → pane). Tiap tab = titik status agent, `nomor · label`, jumlah pane; `+ Tab`. API: `tab.list {workspace_id}`, `tab.focus`, `tab.create {workspace_id, cwd, focus}`, `tab.rename`, `tab.move`, `tab.close`; event `tab_*`. Tab bar milik TUI disembunyikan di client GUI (spike 1: cari opsi config; `ui.hide_tab_bar_when_single_tab` saja tidak cukup).
- Tidak ada tombol split/zoom/tutup pane di GUI (user menolak bar itu). Aksi pane lewat keybinding herdr di dalam client, **atau klik kanan**.
- **Klik kanan di pane = menu native GUI** (keputusan user), bukan context menu TUI:
  - GUI mencegat `contextmenu`/mouse kanan di xterm.js sebelum diteruskan ke PTY, jadi menu TUI tidak pernah terbuka dari GUI.
  - Hit-test: posisi piksel → sel (ukuran sel dari xterm.js) → cocokkan dengan `pane.layout` (`panes[].rect {x,y,width,height}` dalam sel layar client, contoh nyata: `area {x:36,y:1,width:281,height:70}`). Pane yang kena difokuskan dulu (`pane.focus`).
  - Item menu: Split ke kanan / ke bawah (`pane.split`), Zoom (`pane.zoom`), Rename… (`pane.rename`), Pindah ke tab/space ▸ (`pane.move`: tab yang ada, tab baru, space baru), Salin isi layar (`pane.read visible`), Tempel (kirim teks clipboard ke PTY), Tutup pane (`pane.close`; konfirmasi bila agent `working`).
  - `Shift` + klik kanan = passthrough: klik kanan diteruskan apa adanya ke PTY untuk program di pane.
  - Spike 5: koordinat `pane.layout` milik client yang mana saat TUI terminal dan GUI attach bersamaan dengan ukuran berbeda. Jika milik client lain, hitung ulang dari `splits[].ratio` terhadap ukuran grid xterm GUI.
- Kanan: xterm.js client TUI, langsung di bawah tab session. Split pane, border, dan isi pane digambar client herdr; GUI tidak menggambar pane sendiri.
- Bawah: status bar (session aktif, status socket, path checkout space aktif, pane fokus, versi herdr/protocol).
- Tema gelap mengikuti palet prototipe; font terminal mengikuti font monospace sistem/konfigurasi.

### Rename (semua lewat GUI)

- **Space**: inline di sidebar. Pemicu: klik dua kali, `F2`, atau klik kanan › Rename. `workspace.rename {workspace_id, label}`. Nama folder worktree tidak berubah (tetap tampil sebagai baris kecil saat edit).
- **Tab**: inline di bar tab. Pemicu: klik dua kali tab, atau klik kanan › Rename. `tab.rename {tab_id, label}`. Nomor tab tetap.
- **Pane**: popover di atas pane (judul pane digambar TUI). Pemicu: klik kanan pane › Rename pane…. `pane.rename {pane_id, label}`.
- Aturan bersama: Enter simpan, Esc batal, klik di luar simpan; kosong = kembali ke nama otomatis herdr; gagal API → nama lama kembali + pesan error singkat.
- **Session**: herdr tidak punya rename session; tidak ada item Rename di menu tab session.

### Kompatibilitas versi

Saat konek, cek `protocol` dari server (sekarang 19). Jika beda dari versi yang dites, tetap jalan tapi tampilkan peringatan di status bar. Kegagalan method API (method tidak dikenal) → tampilkan error yang jelas, jangan crash.

### Mode eksperimen: pane native (B)

Di belakang flag, setelah spike:
1. Ukur latency `pane_output_changed` → `pane.read ansi` → render, pada output cepat (`yes`, build log) dan Claude Code.
2. Pastikan ukuran PTY pane benar tanpa client TUI terattach (siapa yang menentukan rows/cols).
3. Jika keduanya layak: render split dari `pane.layout` dengan satu xterm.js per pane yang di-feed snapshot ANSI. Jika tidak: mode ini dibatalkan dan dicatat alasannya.

## Prasyarat

- Semua OS: Rust toolchain (`rustup`, stable), Node + pnpm, herdr ≥ 0.8.0 di PATH.
- Linux: `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `build-essential`, `libssl-dev`.
- macOS: Xcode Command Line Tools.
- Windows: Microsoft C++ Build Tools + WebView2 Runtime (bawaan Windows 11).
- Mesin dev saat ini (Linux):
- `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `build-essential` — **belum terpasang**, butuh `sudo apt`.
- Node + pnpm (sudah ada).
- herdr ≥ 0.8.0 di PATH.

## Spike wajib sebelum build penuh

1. `HERDR_CONFIG_PATH` dengan sidebar hidden: apakah dibaca oleh client (bukan hanya server), sehingga client GUI tanpa sidebar sementara TUI lain tetap ada sidebar?
2. `workspace.focus` via API: apakah client TUI yang terattach ikut pindah?
3. Dua client (TUI di terminal + client di GUI) pada session yang sama: ukuran layar berbeda → apa yang terjadi pada ukuran pane?

4. Sumber judul utuh: apakah `terminal_title_stripped` / data pane memuat teks lengkap untuk space yang labelnya terpotong (`…`)?
5. Koordinat `pane.layout` saat dua client beda ukuran (lihat bagian klik kanan).
6. Apakah `agent.list` / `agent.get` memuat status `seen` yang dikelola server (field `seen` ada di skema agent view)?

Kalau spike 1 gagal: fallback kirim keybinding `toggle_sidebar` ke PTY setelah attach. Kalau spike 2 gagal: space tabs memakai keybinding TUI (`switch_tab`/`next_workspace`) yang dikirim ke PTY.

## Keputusan tambahan (call saya, dari review builder)

- **Umur server dan environment.** Server herdr adalah daemon terpisah dari client (session tetap `running` tanpa client; `herdr server stop` terpisah), jadi kill PTY client tidak mematikan agent. Tetap diverifikasi di spike 1. Semua spawn `herdr` dari GUI lewat login shell user (`$SHELL -lic 'exec herdr --session …'`) supaya PATH/nvm sama dengan terminal. Untuk session stopped/baru: start server dulu dengan client sekali-pakai **tanpa** `HERDR_CONFIG_PATH` (env bersih), tunggu `herdr.sock` siap, matikan client itu, lalu attach client GUI dengan `HERDR_CONFIG_PATH`. Dengan begitu config GUI tidak pernah sampai ke server.
- **Pembagian tombol keyboard.** GUI hanya mengambil kombinasi `Ctrl+Shift+…`; sisanya diteruskan ke xterm.js apa adanya.
  - `Ctrl+Shift+T` → panel `+ Session`
  - `Ctrl+Shift+W` → tutup tab session (detach)
  - `Ctrl+Shift+1…9` / `Ctrl+Shift+PgUp/PgDn` → pindah tab session
  - `Ctrl+Shift+F` → kotak cari space
  - `Ctrl+Shift+A` → lompat ke agent `waiting` berikutnya
  - `Ctrl+Shift+B` → tampil/sembunyi sidebar
  Copy/paste ikut konvensi terminal Linux (`Ctrl+Shift+C/V`).
- **Mode B (pane native) bukan bagian rencana ini.** Rencana berhenti di pendekatan A + spike 1–4. B jadi rencana terpisah nanti.

## Diserahkan ke builder

- Struktur kode, nama modul, framework frontend (vanilla/Svelte/React).
- Library PTY dan notifikasi di Rust.
- Format pesan IPC Tauri.
- Strategi test (unit untuk model state dari event; integrasi terhadap server herdr nyata di session sekali-pakai).
