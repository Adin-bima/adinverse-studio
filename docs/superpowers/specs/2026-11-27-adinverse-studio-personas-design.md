# Adinverse Studio: rename, engine gate, dan tim persona — design

Tanggal: 2026-11-27
Status: draft, menunggu approval
Lanjutan dari: `2026-11-26-herdr-shell-design.md`

## Intent

Kerja paralel dengan agent coding sekarang selalu memakai agent serba-guna (`general-purpose`). Setiap agent mulai dengan konteks kosong, tidak tahu perannya, dan tidak tahu batas memori mesin. Akibatnya aturan diulang di setiap prompt, konteks agent utama penuh oleh output mentah, dan paralelisme dibatasi kasar (maks 2 agent) supaya PC tidak crash.

Yang diinginkan: **tim persona bawaan aplikasi**. Satu orchestrator membagi kerja ke senior per bidang. Senior memecah kerja ke asisten yang jalan paralel. Aplikasi menjaga agar paralelisme tidak melebihi kekuatan laptop. Jumlah persona dan asisten diatur per laptop.

Sekalian, aplikasi berganti nama dari **Herdr Shell** menjadi **Adinverse Studio**. Engine tetap herdr dan herdr tetap diberi kredit sebagai engine utama.

## Goals

1. Rename ke Adinverse Studio, dengan migrasi sekali jalan untuk instalasi lama.
2. Gate sumber daya bernama (`heavy`, `browser`) dengan slot yang bisa dipegang lintas banyak perintah, plus peminjaman akun uji dari pool.
3. Enam persona bawaan beserta definisi asisten, dipasang ke config agent dari aplikasi.
4. Pengaturan per laptop: persona on/off, jumlah asisten, slot gate, dengan preset berdasarkan RAM.
5. Lapisan project: setiap project membawa aturan, skill, pool akun, dan daftar perintah berat sendiri, di lokasi yang bisa diatur.

## Non-goals

- Engine sendiri. herdr tetap engine (keputusan 2026-11-27).
- Dukungan persona untuk agent selain Claude Code di v1. Codex, Gemini, dll. menyusul.
- Menyimpan password atau secret di aplikasi. Aplikasi hanya tahu **nama** variabel env.

## Anti-goals

- **Data klien di repo ini.** Nama project, ticket key, akun, atau istilah klien tidak boleh muncul di kode, persona bawaan, contoh, atau commit. Semua yang spesifik project tinggal di lapisan project.
- **PC crash karena paralelisme.** Fitur ini gagal walaupun "jalan" kalau 10 asisten bisa sekaligus menjalankan test atau browser tanpa gate.
- **Konteks orchestrator kebanjiran.** Kalau output asisten naik mentah ke orchestrator, masalah awalnya tidak terselesaikan.
- **Asisten berebut akun yang sama.** Dua proses dengan akun yang sama saling menendang session login.

## Kredit

herdr adalah engine utama Adinverse Studio. Kredit wajib tampil di:
- README, baris pertama setelah judul: "Adinverse Studio adalah GUI di atas [herdr](https://herdr.dev). Session, pane, dan agent dijalankan oleh herdr."
- Dialog Tentang di aplikasi: "Engine: herdr <versi terdeteksi>" dengan tautan ke herdr.dev.
- `adinverse-studio-cli --version` mencetak versi herdr yang dipakai.

## Bagian 1 — Rename

| Hal | Lama | Baru |
|---|---|---|
| Nama app (`productName`) | Herdr Shell | Adinverse Studio |
| `identifier` Tauri | `dev.adin.herdr-shell` | `dev.adin.adinverse-studio` |
| Binary GUI | `herdr-shell` | `adinverse-studio` |
| Binary CLI | `herdr-shell-cli` | `adinverse-studio-cli` |
| Nama server MCP | `herdr-shell` | `adinverse-studio` |
| Repo GitHub | `herdr-shell` | `adinverse-studio` (GitHub mengalihkan URL lama) |
| Lock slot | `heavy.slot<n>.lock` | tetap, di folder data baru |

Identifier diganti (bukan dipertahankan). App masih alpha dan pemakainya satu orang, jadi ini waktu termurah.

**Migrasi sekali jalan**, saat Adinverse Studio pertama kali start dan folder data baru belum ada:
1. Salin isi folder data lama (`state.json`, `queue.json`, reminder, settings/limits) ke folder data baru. Folder lama dibiarkan.
2. Untuk setiap agent yang punya entri MCP `herdr-shell`: tambah entri `adinverse-studio` (perintah CLI baru), hapus entri lama. Aturan pemasang MCP yang ada tetap berlaku (backup sekali, tulis atomik, tolak file yang tidak bisa dibaca).
3. Tulis penanda migrasi di folder data baru supaya tidak diulang.
4. Tampilkan satu notifikasi ringkas: apa yang dipindah, dan bahwa app lama bisa di-uninstall.

Nama tool MCP berubah prefiks di sisi agent (`mcp__herdr-shell__*` jadi `mcp__adinverse-studio__*`). Nama tool-nya sendiri tidak berubah.

## Bagian 2 — Gate bernama dan peminjaman

### Gate

Gate `heavy` yang sekarang (`gate/rules.rs`, `gate/slots.rs`) diperluas jadi **gate bernama**:

| Gate | Default slot | Isi |
|---|---|---|
| `heavy` | 2 | test runner, type check, build, dev server, install dependency |
| `browser` | 4 | sesi browser otomatis (playwright dsb.) dari buka sampai tutup |

- Jumlah slot per gate diatur di Pengaturan (dan oleh preset RAM). Aturan level memori yang ada tetap berlaku untuk semua gate: slot pertama boleh di OK/TIGHT, slot berikutnya hanya di OK.
- Project boleh menambah gate sendiri lewat lapisan project (misalnya `docker`), dengan default 1 slot.

### Dua cara memegang slot

1. **Bungkus satu perintah** (sudah ada): `adinverse-studio-cli heavy [--gate <nama>] [--expect <MB>] -- <cmd>`. `--gate` default `heavy`.
2. **Lease lintas perintah** (baru), untuk browser yang hidup lintas banyak perintah:
   - `acquire_slot(gate, expect_mb?, timeout_s?, holder)` → `{lease_id, slot}` atau `{granted:false, reason}`.
   - `release_slot(lease_id)`.
   - `list_leases()` → semua lease aktif (gate, slot, holder, umur).
   - Lease dipegang oleh proses server MCP pemanggil. Kalau proses itu mati (session agent ditutup), lease lepas otomatis. Lease juga punya batas umur (default 60 menit, bisa diperpanjang dengan `renew_lease`) supaya asisten yang lupa release tidak mengunci slot selamanya.
   - Versi CLI untuk script: `adinverse-studio-cli lease acquire|release|list`.

### Pool akun

- Lapisan project mendaftarkan pool: nama pool dan daftar **nama** akun. Contoh generik: pool `admin` = `ADMIN1..ADMIN10`, pool `bo` = `BO1..BO10`. Isi kredensial tetap di file env project, aplikasi tidak pernah membacanya.
- `lease_account(pool | pools[], holder, timeout_s?)` → `{lease_id, accounts: {admin: "ADMIN3", bo: "BO7"}}`. Akun antar pool **tidak berpasangan**: setiap pool memberi akun kosong mana saja, tanpa menunggu indeks yang sama.
- `release_account(lease_id)`, dan ikut lepas otomatis seperti lease slot.
- Satu akun hanya dipegang satu holder pada satu waktu. Ini yang mencegah asisten saling menendang session login.

### Status di GUI

Status bar dan panel antrean yang ada ditambah: pemakaian per gate (`heavy 1/2`, `browser 3/4`), lease akun aktif, dan holder-nya.

## Bagian 3 — Persona

### Approaches yang dipertimbangkan

1. **Setiap persona dan asisten = session agent sendiri di pane herdr (dipilih pemilik).** Komunikasi lewat pesan antar pane (`herdr agent prompt <pane>`), menunggu lewat `herdr agent wait`, state dari `herdr agent list`. Setiap anggota tim bisa dilihat dan diajak bicara langsung oleh user, dan lease cukup dipegang per pane. Biaya: ±500 MB per session Claude walau idle, jadi asisten dibuat per tugas dan dipensiunkan (lihat Siklus hidup).
2. **Bertingkat dalam satu session** (senior dan asisten sebagai subagent). Lebih ringan, tapi anggota tim tidak terlihat, tidak bisa diajak bicara langsung, dan bergantung pada subagent bertingkat. Ditolak.
3. **Datar: orchestrator memanggil semua asisten sebagai subagent.** Konteks orchestrator kebanjiran. Ditolak karena melawan tujuan utama.

### Tim per lingkup kerja

- **Tim** = satu orchestrator + senior miliknya sendiri. Senior tidak dipakai bersama antar tim, supaya konteks tidak tercampur (keputusan pemilik).
- Jenis tim:
  - **Epic**: satu tim untuk satu epic fitur baru. Lingkupnya kunci epic. Komposisi default: semua senior yang aktif.
  - **Bugfix**: satu tim untuk antrean bug di fitur yang sudah ada, tidak terikat epic. Komposisi default ramping: senior FE + QA + BE, tanpa product dan designer.
- **Triage di tim bugfix:** sebelum membagi tugas, orchestrator menentukan ranah bug: FE, BE, atau keduanya. Caranya: minta Senior BE mem-probe endpoint terkait (respons sesuai kontrak atau tidak) dan Senior FE mengecek apakah FE mengirim/menampilkan data dengan benar, lalu putuskan dari bukti itu. Hasil triage (ranah + bukti singkat) dicatat di folder hasil tugas. Ranah BE pada project yang BE-nya dikerjakan tim lain → Senior BE membuat packet evidence, bukan perbaikan. Tim epic tidak perlu triage karena ranah sudah jelas dari tiket.
- Biasanya berjalan 2 tim (1 epic + 1 bugfix). Epic tambahan = tim tambahan, sejauh preset mengizinkan.
- Komposisi bisa diubah saat membuat tim. Senior yang belum dibuat bisa ditambahkan belakangan oleh orchestrator lewat `spawn_senior(persona)` (orchestrator tidak membuat senior di tim lain).
- Batas asisten, gate, dan pool akun **global lintas tim**: semua tim berbagi kuota yang sama.
- Setiap tim punya nama (`epic-<kunci>` atau `bugfix`), folder hasil sendiri, dan pesan hanya boleh dikirim ke pane dalam tim yang sama. Tim yang selesai ditutup dari panel: semua pane-nya ditutup, folder hasil tetap.

### Siklus hidup

- **Orchestrator dan senior: pane yang selalu menyala** selama tim hidup, supaya punya ingatan. Senior yang dimatikan di Pengaturan tidak dibuat.
- **Asisten: pane per tugas.** Senior meminta Studio membuat asisten (`spawn_assistant(bidang, tugas, cwd?, branch?)`). Studio menunggu slot `assistant:<bidang>`, membuat pane (di worktree bila `branch` diisi), lalu menjalankan agent dengan persona asisten dan amplop tugas.
- **Lapor:** asisten menulis laporan dan artefak (screenshot, evidence, log) ke folder hasil tugas, lalu mengirim pesan ringkas ke pane senior. Saat lapor, asisten **melepas slot `heavy`, slot `browser`, dan akun pinjaman**. Yang tetap dipegang hanya slot `assistant:<bidang>`.
- **Review:** senior menolak dengan mengirim catatan ke pane yang sama (asisten mengambil lagi slot atau akun yang dibutuhkan), atau menerima dengan `retire_assistant(pane)`.
- **Pensiun:** Studio menutup pane dan melepas semua lease tersisa. Worktree dan branch tetap ada.
- **Pengaman:** laporan yang tidak di-review dalam 30 menit membuat asisten dipensiunkan otomatis (laporan tetap di file, senior diberi notifikasi). Pane asisten yang mati sendiri ditandai gagal, lease-nya dilepas, senior diberi tahu.

### Pesan antar pane

- Setiap pesan dibungkus amplop: `[studio from=<pane> persona=<nama> task=<id>] <isi>`. Pengiriman lewat tool `send_message(pane | persona, isi)` di MCP Studio, yang menambahkan amplop dan menolak pengirim palsu.
- Teks dari `agent prompt` masuk ke penerima seperti ketikan user. Karena itu setiap persona dipasang dengan aturan: **approval hanya sah kalau diketik langsung oleh user di pane itu**. Pesan bertanda amplop tidak pernah dianggap approval user. Contohnya, posting ke tracker tidak terjadi hanya karena senior menulis "user sudah setuju".
- Approval untuk tindakan keluar (tracker, push, merge) hanya lahir dari klik user di daftar approval Studio (atau dari daftar izin project di mode full auto). Orchestrator tidak bisa memberi approval dan meneruskan pesan tidak membuat approval; ia hanya meminta user mengklik.

### Daftar persona bawaan

| Persona | Asisten (default maks) | Tugas inti |
|---|---|---|
| Orchestrator | — | Baca tugas atau tiket, pecah, bagi ke senior, jaga gate dan memori, gabungkan hasil, siapkan draft untuk user. Tidak menulis kode. Semua tulisan ke tracker atau pihak luar lewat draft dan approval user. |
| Senior Product | 2 | Spec fitur, AC, pecah spec jadi tiket, laporan. Asisten **Riset** (cek tiket yang sudah ada atau diparkir, riwayat, perilaku sekarang dari kode, hasil = fakta + sumber tanpa usulan) dan asisten **Penulis** (draft tiket, AC, test case umum, catatan produk, laporan). |
| Senior Designer | 0 | Baca desain (mis. Figma) jadi catatan desain untuk FE, review visual hasil FE terhadap desain, jaga aturan desain project. Boleh membuat mockup di file draft sendiri, tidak boleh mengubah file desain tim. Desain yang belum ada ditandai, tidak dikarang. |
| Senior BE | 5 | API spec (kontrak usulan), cek kontrak spec vs swagger vs FE, probe API, packet evidence bug. Di project dengan kode BE sendiri: rencana dan review implementasi. Asisten: kerja per endpoint atau per modul (implementasi + test, atau probe + spec + evidence). |
| Senior FE | 10 | Rencana teknis, review hasil asisten, penggabungan antar-asisten. Asisten: kerja per tiket atau per file di worktree masing-masing. |
| Senior QA | 10 | Test plan, verifikasi setiap FAIL, draft laporan QA, pemeliharaan basis pengetahuan alur QA. Asisten: jalankan test case di browser dengan akun pinjaman masing-masing. |

Angka asisten adalah **batas paralel**, bukan jumlah file. Setiap bidang punya satu definisi asisten.

### Mode otomatis

Setiap tim punya mode, dipilih saat membuat tim dan bisa diganti kapan saja dari sidebar (menu tim):

| Mode | Keputusan internal tim | Tindakan keluar |
|---|---|---|
| **Manual** (default) | Senior dan orchestrator bertanya ke user untuk acc hasil, revisi, dan merge ke branch kerja | Selalu menunggu user |
| **Full auto** | Jalan tanpa user: acc hasil asisten, revisi, merge ke branch kerja tim, test, triage | Hanya tindakan yang dicentang di daftar izin project yang jalan sendiri. Sisanya dikumpulkan di satu daftar approval |

- **Tindakan keluar hanya lewat Makefile project.** Agent tidak pernah menjalankan perintah sistem untuk tindakan keluar secara langsung (`git push`, `gh`, skrip PR/merge, skrip tracker). Setiap project menyediakan satu Makefile tim (`STUDIO.md` frontmatter `auto.makefile`) yang target-targetnya membungkus perintah sistem itu. Agent memanggil `make -f <makefile> <target> ARGS...`.
- **Katalog target:** `push`, `open-pr`, `merge-shared` (merge ke branch bersama seperti develop), `merge-release` (merge ke branch rilis/main), `tracker-comment`, `tracker-transition`, `tracker-create`, `upload-evidence`. Project boleh menambah target sendiri dan menandainya sebagai tindakan keluar di `STUDIO.md`.
- **Daftar izin** = nama target, default kosong, disimpan Studio (bukan di repo) dan ditampilkan di Pengaturan Studio sebagai kotak centang per project. `auto.external: [push, open-pr]` di `STUDIO.md` hanyalah saran yang bisa disalin lewat "Pakai saran", karena file itu bisa disunting agent. `merge-release` diberi peringatan saat dicentang.
- **Penegakan:**
  - Hook `PreToolUse` selalu menolak perintah sistem tindakan keluar (pola dari `auto.external_patterns` di `STUDIO.md`, misalnya `git push`, `gh pr`, skrip merge/tracker), di mode apa pun, dengan pesan berisi target make yang benar.
  - Pemanggilan `make -f <makefile tim> <target>` hanya diloloskan setelah `request_approval(target, ringkasan)` menjawab `approved` untuk pane itu: otomatis bila tim full auto dan target ada di daftar izin, selain itu setelah user menyetujui di daftar approval.
  - Aturan "approval hanya sah dari user" tetap berlaku untuk semua target di luar daftar izin.
- **Daftar approval:** bagian "Agent butuh kamu" di sidebar mengelompokkan permintaan per tim; satu klik untuk setujui, tolak, atau setujui semua untuk satu tim.
- **Jejak:** setiap tindakan yang dijalankan otomatis dicatat di folder hasil tim (waktu, pane, tindakan, ringkasan, hasil). Ringkasan harian dikirim sebagai satu notifikasi.
- **Tanda agent auto:** setiap pane di tim full auto ditandai, supaya beda dari agent biasa: tag `AUTO` kecil di setiap item sidebar (bukan hanya di judul tim), prefiks `[auto]` di label pane herdr (`herdr pane report-metadata`), dan titik status dengan cincin putus-putus. Agent biasa tidak punya tanda apa pun.
- **Berjalan sampai selesai:** tim full auto bekerja sendiri sampai lingkup tugasnya habis, tanpa menunggu user di antara langkah. Lingkup dipilih saat tim dibuat; definisi selesai per lingkup **diambil dari `## Definisi selesai` di `STUDIO.md` project** (contoh di bawah untuk project perusahaan):

  | Lingkup | Contoh perintah | Selesai bila |
  |---|---|---|
  | Daftar plan | "jalankan 10 plan ini" | setiap plan sudah dieksekusi, lolos review per task dan review akhir, berurutan sesuai daftar |
  | Satu epic | "kerjakan epic X" | setiap tiket epic sudah dikerjakan, lolos review dan QA internal, dan lolos QA perusahaan |
  | Query tracker | "selesaikan semua tiket In Progress milik saya" | setiap tiket hasil query (diambil sekali saat mulai) sudah dikerjakan, lolos QA internal, dan **lolos QA perusahaan** (tester manusia) |

- **Menunggu QA perusahaan:** setelah tiket diserahkan ke tester manusia, tiket berstatus `nunggu QA` dan tidak memakai asisten. Orchestrator mengecek status tracker berkala (default 30 menit, lewat pengingat Studio, bukan loop). Senior yang tidak punya kerja selama menunggu boleh dipensiunkan dan dibuat ulang saat dibutuhkan, dengan ringkasan konteks dari folder hasil. Tiket yang dikembalikan tester (gagal QA) otomatis jadi tugas perbaikan di tim yang sama, lalu diserahkan lagi.
- **Syarat untuk lingkup yang melibatkan QA perusahaan:** tiket hanya bisa sampai ke tester kalau tindakan keluar terkait (`merge-shared`, `tracker-transition`, `tracker-comment`) ada di daftar izin. Kalau tidak, tim tetap jalan, tapi setiap serah terima berhenti di daftar approval.
- **Laporan dan akhir:** setelah semua butir lingkup selesai, orchestrator mengirim satu laporan ringkas (notifikasi + file di folder hasil): per butir, hasil, commit/PR, dan status QA. Tim berhenti menerima tugas, tandanya berubah jadi `AUTO · selesai`. Kalau buntu (gagal berulang, butuh keputusan di luar wewenang), tim tidak menebak: berhenti di butir itu, masuk "Agent butuh kamu", lanjut ke butir lain yang tidak bergantung, dan kembali ke butir itu setelah dijawab.
- **Rem darurat:** menu tim "Jeda" menghentikan pengiriman tugas baru dan menolak semua `request_approval` sampai dilanjutkan. Tim dalam mode full auto ditandai badge `AUTO` di sidebar.

### Kelas kerja yang wajib diikuti setiap persona

- **Ringan, bebas paralel** sampai batas asisten: baca kode, edit file, tracker, HTTP probe, menulis dokumen.
- **Berat, lewat gate `heavy`**: setiap perintah di daftar perintah berat project, selalu dibungkus `adinverse-studio-cli heavy`.
- **Browser, lewat gate `browser`**: `acquire_slot` sebelum membuka browser, `release_slot` setelah menutupnya.
- **Akun**: asisten yang login (browser atau probe) wajib `lease_account` dulu dan memakai akun pinjamannya saja. BE dan QA memakai pool yang sama.

### Kontrak laporan

Setiap asisten mengembalikan ke seniornya: status (selesai / gagal / butuh keputusan), ringkasan ≤ 15 baris, file yang diubah, bukti (perintah + hasil singkat), dan path file untuk detail panjang. Setiap senior mengembalikan ke orchestrator: hasil gabungan dengan format yang sama. Output mentah (log test, isi halaman) ditulis ke file, tidak dikembalikan sebagai teks.

### Bentuk di Claude Code

- Persona dipasang sebagai file agent di `agents/` setiap config dir Claude Code yang dipilih, dengan prefiks `studio-` supaya tidak bentrok dengan agent milik user: `studio-orchestrator`, `studio-senior-fe`, `studio-fe-assistant`, dst. Setiap pane dijalankan dengan `claude --agent studio-<persona>`, jadi persona adalah peran utama session itu, bukan subagent.
- Asisten tidak membuat pane lain. Hanya senior yang boleh memanggil `spawn_assistant` untuk bidangnya sendiri, dan hanya orchestrator yang boleh membangunkan senior.
- Model default: orchestrator dan senior memakai model terkuat. Asisten memakai model menengah. Asisten Riset product boleh memakai model ringan. Bisa diubah di Pengaturan.
- File persona yang dipasang ditandai sebagai milik aplikasi (header komentar). Pemasang hanya mengubah atau menghapus file bertanda itu, tidak pernah menyentuh file agent lain.
- Batas asisten ditegakkan oleh Studio, bukan oleh instruksi: `spawn_assistant` menunggu slot `assistant:<bidang>` dan gate memori yang sudah ada sebelum membuat pane.

### Pengaturan per laptop

Bagian baru "Tim" di dialog Pengaturan:
- Toggle per persona. Persona yang off tidak dipasang (file-nya dihapus).
- Angka batas asisten per bidang, dan slot per gate.
- Tombol preset: aplikasi membaca total RAM dan menawarkan preset.

Biaya dasar: setiap session Claude ±500 MB walau idle. Tim epic penuh (orchestrator + 5 senior) ≈ 3 GB, tim bugfix ramping (orchestrator + 3 senior) ≈ 2 GB. Karena itu preset punya **batas tim** dan **batas total asisten bersamaan** di semua bidang.

| Preset | RAM | Batas tim | Batas asisten FE / QA / BE / Product | Total asisten bersamaan | Slot heavy / browser |
|---|---|---|---|---|---|
| Ringan | ≤ 16 GB | 1 (senior dipilih manual) | 2 / 2 / 1 / 1 | 2 | 1 / 1 |
| Sedang | 17–31 GB | 2 | 5 / 5 / 3 / 2 | 6 | 2 / 2 |
| Kuat | ≥ 32 GB | 3 | 10 / 10 / 5 / 2 | 12 | 2 / 4 |

Angka preset adalah titik awal yang bisa diubah manual. Batas atas input mengikuti batas yang ada (slot 1–8), dan asisten 0–10.

- Tool `team_config()` di MCP mengembalikan persona aktif, batas asisten, slot gate, dan lapisan project yang berlaku untuk folder pemanggil.

### Sidebar mode Studio (pemantauan)

Tidak ada panel baru. Sidebar yang ada (daftar space) mendapat toggle mode di paling atas: **Default** | **Studio**. Mockup: https://claude.ai/artifact/3NfncgZGnjyw31cqtCUCVe

- **Default**: sidebar seperti sekarang (space dikelompokkan per repo, worktree menjorok).
- **Studio**: struktur dan gaya sama persis, isinya diganti:
  - judul `Tim · <session>`, kotak cari "Cari tim, persona, tugas", chip filter Semua / Butuh kamu / Jalan / Antre;
  - grup = tim (`epic-<kunci>`, `bugfix`), bisa ditutup seperti grup repo;
  - item = orchestrator dan senior; asisten menjorok di bawah seniornya dengan garis kiri, seperti worktree di bawah checkout utama;
  - setiap item: titik status, nama, badge status bila bukan "kerja" (butuh kamu, antre, review, revisi, gagal), deskripsi tugas, dan baris mono kecil (slot, akun, umur);
  - tombol "+ Tim" menggantikan "+ Space" / "+ Worktree";
  - bagian "Agent butuh kamu" tetap; di bawahnya bagian kecil **Kuota** (heavy, browser, asisten, pool akun), baris yang penuh diberi warna peringatan.
- Klik item → fokus ke pane itu. Asisten yang dipensiunkan hilang dari daftar.
- Mode tersimpan per session. Mode Studio hanya muncul kalau fitur tim aktif di Pengaturan.
- Data dari state agent herdr, event lease Studio, dan label tugas dari amplop pesan. Berbasis event, tanpa polling tambahan, tanpa ilustrasi.
- **Animasi pesan:** setiap `send_message` memunculkan titik kecil yang bergerak di tepi kanan sidebar (jalur kosong ±20 px di kanan baris, bukan di garis pohon kiri) dari baris pengirim ke baris penerima (±500 ms, turun = tugas, naik = laporan), selama pesan jalan baris pengirim diberi border dashed magenta pudar dan baris penerima border dashed magenta penuh (tetap ±800 ms setelah titik sampai). Titik juga magenta. Warna ini sengaja beda dari selected (biru solid) dan dari semua warna status. Hanya CSS `transform`/`opacity`, tanpa loop JS. Posisi diukur sekali per pesan. Maksimal 3 animasi bersamaan (sisanya dilewati). Hanya saat mode Studio aktif dan grup tim terbuka.
- Fallback tanpa gerakan (chip `↑ <penerima>` / `↓ <penerima>` di baris pengirim, memudar ±2 detik) bila `prefers-reduced-motion`, atau mode render Linux "Render CPU" / "Matikan compositing".

## Bagian 4 — Lapisan project

Setiap project menyediakan satu file **Markdown** konfigurasi tim, `STUDIO.md`. Aplikasi mencarinya dengan urutan:
1. Path yang didaftarkan untuk repo itu di Pengaturan (untuk project yang tidak boleh menyimpan file tooling di repo-nya sendiri, file ini bisa ada di repo dokumentasi terpisah).
2. `STUDIO.md` di root repo.

Bentuk file: frontmatter YAML untuk nilai yang dibaca aplikasi, lalu bagian-bagian Markdown yang dibaca persona.

Frontmatter (dibaca Studio, divalidasi saat file berubah; error tampil di Pengaturan):
- `rules`: daftar path dokumen aturan per persona.
- `skills`: skill per persona.
- `heavy_commands`: pola perintah yang wajib lewat gate `heavy`.
- `gates`: gate tambahan dan slot default-nya.
- `account_pools`: nama pool, daftar nama akun, file env tempat kredensialnya.
- `limits`: batas asisten maksimum project ini (tidak melebihi pengaturan laptop).
- `auto`: `makefile` (path Makefile tim), `external` (saran daftar izin; yang berlaku disimpan Studio), `external_patterns` (pola perintah sistem yang selalu ditolak hook).

Bagian Markdown (dibaca persona, ditulis bebas oleh pemilik project):
- `## Definisi selesai` — **wajib**. Per lingkup (plan, epic, query tracker): kapan satu butir dianggap selesai. Project pribadi bisa berhenti di "lolos QA internal + review"; project perusahaan bisa mewajibkan "lolos QA perusahaan" dengan status tracker yang menandainya (misalnya status tiket `QA Approved`) dan siapa tester-nya.
- `## Alur QA` — cara QA internal (env, akun, perintah) dan cara serah terima ke QA perusahaan bila ada (status tujuan, siapa di-mention, format komentar).
- `## Aturan project` — hal lain yang tidak masuk dokumen `rules`.

Orchestrator tim full auto membaca `## Definisi selesai` saat tim dibuat dan menulis ulang ringkasannya di laporan awal tim, supaya user bisa mengecek tafsirannya. Tanpa bagian itu, mode full auto tidak bisa dipilih untuk project tersebut (Studio menampilkan alasannya).

Persona bawaan bersifat generik. Saat mulai, persona memanggil `team_config()` dan membaca dokumen `rules` miliknya. Semua pengetahuan spesifik project datang dari situ.

Lapisan project untuk project klien ditulis di repo dokumentasi masing-masing, bukan di repo ini.

## Keputusan setelah review builder

Keputusan penulis spec, bisa dibatalkan pemilik.

1. **Gate ditegakkan oleh hook, bukan hanya instruksi.** Pemasang persona juga memasang hook `PreToolUse` (Bash) milik aplikasi. Perintah yang cocok dengan `heavy_commands` atau peluncuran browser tanpa pembungkus gate atau lease aktif ditolak, dengan pesan berisi perintah yang benar. Hook ini ikut aturan kepemilikan file persona: dipasang dan dihapus hanya oleh aplikasi, ditandai sebagai milik aplikasi, dan tidak menyentuh hook lain.
2. **Pemegang lease = pane id.** Setiap pane hanya satu agent, jadi tidak perlu nama holder buatan. Lease lepas saat agent melepasnya, saat pane ditutup (Studio memantau pane), atau saat batas umur 15 menit habis tanpa `renew_lease` (diperpanjang otomatis oleh setiap pemakaian gate).
3. **Config dir.** Persona dan hook dipasang ke setiap config dir Claude Code yang terdeteksi (`~/.claude` dan dir dari `CLAUDE_CONFIG_DIR` yang pernah dipakai session herdr), dengan kotak centang per dir di dialog. Pane persona dijalankan dengan `CLAUDE_CONFIG_DIR` yang dipilih untuk project itu. Pemasang MCP diperluas dengan cara yang sama.
4. **Batas asisten global per bidang.** Gate `assistant:<bidang>` (misalnya `assistant:fe` 10 slot) plus batas total asisten bersamaan, berlaku lintas semua session. Slot dipegang pane asisten dari dibuat sampai dipensiunkan.
5. **Orchestrator.** Dibuat dari menu "+ Space" ("Tim baru": pilih jenis epic/bugfix, kunci epic, dan komposisi senior), yang membuka satu space berisi pane orchestrator dan pane senior tim itu, atau lewat argumen `persona` di `queue_task`. `CLAUDE.md` milik user tidak pernah diubah.
6. **Masa transisi rename.** Satu rilis setelah rename, `herdr-shell-cli` tetap ada sebagai shim yang meneruskan ke `adinverse-studio-cli` dan memakai folder data baru, jadi gate tidak terbelah. Kalau app lama terdeteksi masih berjalan, app baru meminta app lama ditutup sebelum migrasi. Shim dihapus di rilis berikutnya.
7. **`queue_task` kenal persona.** Argumen opsional `persona`. Task berpersona menghitung ke batas bidang yang sama.
8. **Akun tidak berpasangan** antar pool (jawaban pemilik).

## Urutan kerja

1. Rename + migrasi + kredit herdr.
2. Gate bernama, lease slot, pool akun, dan tampilannya di GUI.
3. Persona bawaan, pemasang, Pengaturan "Tim", preset RAM, `team_config()`.
4. Lapisan project pertama (di luar repo ini), lalu script gate lama di project itu dipensiunkan.

Setiap langkah dirilis sendiri (alpha), dengan build dan rilis lokal seperti biasa.

## Diserahkan ke builder

- Mekanisme lock untuk lease yang dipegang proses MCP (lanjutan dari lock file `heavy.slot<n>.lock`).
- Skema frontmatter `STUDIO.md` dan validasinya.
- Teks prompt setiap persona, mengikuti tugas dan kontrak laporan di atas.
- Letak dan tampilan bagian "Tim" di Pengaturan, mengikuti gaya dialog Pengaturan yang ada.
- Detail migrasi Windows (app lama dan baru terpasang berdampingan).

## Risiko yang harus dicek di awal

- **Pesan ke agent yang sedang bekerja.** Cek perilaku `herdr agent prompt` saat agent penerima `working`: apakah teks masuk antrean input Claude Code atau mengganggu giliran yang sedang jalan. Kalau mengganggu, `send_message` menunggu penerima `idle`/`waiting` lewat `herdr agent wait` dan menyimpan pesan di kotak masuk Studio sampai terkirim.
- **Panjang pesan.** Isi panjang (laporan, plan) dikirim sebagai path file, pesannya cukup ringkasan + path.
- **RAM nyata per session.** Ukur session Claude idle dan aktif di mesin pemilik sebelum mengunci angka preset.

## Tambahan: asisten sebagai subagent

Permintaan pemilik setelah plan 3a-2 ditulis: asisten bisa dijalankan sebagai subagent Claude Code (tool `Agent` di session senior), bukan sebagai pane herdr sendiri. Pendekatan 2 di "Approaches yang dipertimbangkan" tetap ditolak sebagai bentuk utama; ini pilihan per bidang, dan bawaannya tetap pane.

- **Pengaturan:** `team.json` mendapat `assistantModes`, peta per bidang asisten (`fe`, `qa`, `be`, `product`) dengan nilai `pane` atau `subagent`. Bidang yang tidak ada di peta = `pane`. Bagian "Tim" di Pengaturan menampilkan pilihan "Jalankan asisten sebagai: Pane / Subagent" per bidang. Product punya satu mode untuk Riset dan Penulis. Mode dibaca setiap kali `spawn_assistant` dipanggil; asisten pane yang sudah hidup tidak ikut berubah.
- **Alur:** senior tetap memanggil `spawn_assistant` dengan argumen yang sama. Di mode subagent, Studio menjalankan semua pemeriksaan peran, bidang, dan persona, memberi id tugas dan folder `tasks/<id>/`, lalu menjawab tanpa membuat pane: `{spawned:false, mode:"subagent", subagent_type:"studio-<persona asisten>", task_id, results_dir, prompt}`. Senior lalu memanggil tool `Agent` dengan `subagent_type` dan `prompt` itu persis. File `agents/studio-<persona>.md` yang sudah dipasang dipakai apa adanya sebagai definisi subagent (frontmatter `name`, `description`, `model`; tanpa `tools`, jadi tool MCP Studio ikut terwarisi).
- **Folder kerja:** subagent bekerja di folder kerja senior. `branch` dan `cwd` ditolak di mode subagent, karena tanpa pane tidak ada worktree. Tugas yang butuh worktree sendiri memakai mode pane.
- **Slot dan gate:** subagent tidak mengambil slot `assistant:<bidang>` maupun `assistant:total`, dan tidak dihitung ke `limits` project. Batas itu ada untuk RAM session (±500 MB per session), sedangkan subagent hidup di dalam session senior. Batas bidang 0 tetap berarti asisten bidang itu mati. Teks persona senior meminta paling banyak `assistant_limits[<bidang>]` subagent bersamaan (instruksi, tidak ditegakkan Studio). Gate `heavy`, gate `browser`, dan pool akun tetap berlaku lewat hook `PreToolUse` dan tool MCP yang sama, dengan pemegang = pane senior.
- **Identitas:** tool MCP yang dipanggil subagent tercatat atas nama pane senior. Karena itu subagent tidak memanggil `report_task`, `send_message`, `spawn_assistant`, atau `retire_assistant`, dan `team_config()` menjawab untuk senior. Aturan project untuk persona asisten dikirim di dalam prompt.
- **Siklus hidup:** lapor → review → pensiun, juga pensiun otomatis 30 menit, **tidak berlaku** untuk subagent. Hasil kembali langsung ke senior sebagai jawaban akhir tool `Agent` (format kontrak laporan, detail di folder hasil tugas). Menolak = senior memanggil subagent baru dengan catatan revisi. Sebelum selesai, subagent melepas slot `browser` dan akun yang dipegangnya; yang lupa dilepas tertahan atas nama pane senior sampai senior melepasnya atau umur lease 15 menit habis.
- **Yang tidak berubah:** `queue_task` berpersona selalu memakai pane. Subagent tidak tercatat sebagai anggota tim di `teams.json`, tidak tampil di sidebar mode Studio (plan 3b), dan tidak bisa diajak bicara langsung oleh user.
