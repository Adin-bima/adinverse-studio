# MCP server

`adinverse-studio mcp` is a small MCP server over stdio (newline-delimited JSON-RPC 2.0). It
starts no window and no webview, so each agent session can spawn its own copy cheaply.
Register the console binary `adinverse-studio-cli` (next to the app: `/usr/bin` on Linux,
`Contents/MacOS` on macOS, the install folder on Windows); it is much lighter than the GUI
binary. The install dialog picks it on every OS. AppImage: put `adinverse-studio-cli` next to the
`.AppImage` file, otherwise the AppImage itself is registered (heavier) and the dialog
says so. Linux and macOS fall back to the GUI binary when the CLI is missing;
Windows needs `adinverse-studio-cli.exe` (`adinverse-studio.exe` has no stdio).

Migration from Herdr Shell: the first start of Adinverse Studio moves the old MCP entries
(`herdr-shell`) to `adinverse-studio` in every agent where they were installed. The new entry
is written first and the old one is removed only after that succeeds; a transient failure is
retried at the next start. The old binary `herdr-shell-cli` stays for one release as a shim
for configs that were not migrated yet.

Reminders go through the running app when it is open and fall back to the data file
otherwise. `notify` needs the app on macOS and Windows; on Linux it can notify directly.
The reminder remembers the agent pane from `HERDR_SESSION`, `HERDR_WORKSPACE_ID`,
`HERDR_TAB_ID` and `HERDR_PANE_ID`, so clicking the notification opens that pane.

## Setup

Tray "Pasang MCP…" (or the palette command "Pasang MCP ke agent…") opens a dialog that
detects the supported agents and installs or removes the server for each checked row.
The registered command is chosen as above.

| Agent | How | Where |
| --- | --- | --- |
| Claude Code | `claude mcp remove` then `claude mcp add --scope user adinverse-studio -- <cmd> mcp` | Claude Code's user config |
| Codex | `codex mcp remove` then `codex mcp add adinverse-studio -- <cmd> mcp`; without the CLI, `~/.codex/config.toml` | `[mcp_servers.adinverse-studio]` |
| Gemini CLI | file | `~/.gemini/settings.json`, `mcpServers.adinverse-studio` |
| opencode | file | `~/.config/opencode/opencode.json` (or `.jsonc` without comments), `mcp.adinverse-studio` with `type: "local"` |
| Cursor | file | `~/.cursor/mcp.json`, `mcpServers.adinverse-studio` |
| Copilot, Amp, Droid, Kiro, Cline, Kimi, Grok | manual | "Salin konfigurasi" gives the generic snippet below |

File edits change only the `adinverse-studio` entry: other servers, key order and TOML comments
stay. JSON files are re-written pretty-printed with 2-space indent (the original stays in the
`.bak`). A Codex config that writes the servers as an inline table (`mcp_servers = { … }`)
is not changed; the row says so and the TOML snippet can be pasted by hand. The first change to a file in one apply copies it to `<file>.adinverse-studio.bak`, then
the new text is written to a temporary file and renamed over it (permissions kept). A file
that does not parse is left alone ("Konfigurasi tidak bisa dibaca — ubah manual"), and a
symlink pointing outside the home folder is refused. CLIs run without a shell, with the
login shell's environment, from the home folder, with a 2 s timeout per check and 30 s per
change. Claude Code removal tries the user scope first, then the scope `claude mcp get`
reports. When no usable command exists (Windows without `adinverse-studio-cli.exe`), installed
entries can still be removed.

By hand:

```
claude mcp add --scope user adinverse-studio -- /path/to/adinverse-studio-cli mcp
```

Codex, in `~/.codex/config.toml`:

```toml
[mcp_servers.adinverse-studio]
command = "/path/to/adinverse-studio-cli"
args = ["mcp"]
```

Any other client:

```json
{"mcpServers":{"adinverse-studio":{"command":"/path/to/adinverse-studio-cli","args":["mcp"]}}}
```

## Tools

| Tool | Arguments | Result |
| --- | --- | --- |
| `remind` | `message`, `at`, `title?` | `{"id","at","atText"}` |
| `list_reminders` | none | `{"reminders":[{"id","at","atText","message","title"}]}` |
| `cancel_reminder` | `id` | `{"id","cancelled":true}` |
| `notify` | `title`, `body?` | `{"sent":true}` |
| `memory_status` | none | level (OK/TIGHT/LOW/CRITICAL), available RAM, free swap, load per session (GB) |
| `wait_for_capacity` | `expect_mb`, `timeout_s?` (max 600, default 120) | `{"granted":true}` or `{"granted":false,"reason"}` on timeout. Holds no slot. |
| `queue_task` | `title`, `prompt`, `session?`, `cwd?`, `branch?`, `agent?`, `persona?` | the queued task. Launched as a coding agent in a new space (or worktree when `branch` is set) once memory allows. Session and folder default to the calling pane. `persona` (a Studio assistant such as `fe-assistant`, agent `claude` only) makes the task take the `assistant:<field>` and `assistant:total` slots before it queues for the launch, and keep them until it finishes. The queue is strictly head-of-line: a persona task waiting for a full field holds up every task behind it, plain ones included. |
| `list_queue` | none | `{"tasks":[...]}` with status queued, launching, running, done, failed, cancelled |
| `cancel_task` | `id` | `{"id","cancelled":true}`. A running task is stopped in its pane. |
| `team_config` | none | Team config for the calling pane's folder: enabled personas with model, assistant limits, gate slots, team identity (when called from a team pane), and the project layer from `STUDIO.md` (rules, skills, heavy and browser commands, account pool names, errors, warnings). Call it at the start. |
| `spawn_senior` | `persona` | Orchestrator: menambah senior (mis. `senior-designer`) ke tim ini. |
| `spawn_assistant` | `task`, `field?`, `kind?`, `title?`, `cwd?`, `branch?`, `timeout_s?` (max 600, default 300) | Senior: asisten untuk satu tugas di bidang senior pemanggil. Mode pane: `{"spawned":true,"pane","task_id","results_dir"}`, atau `{"spawned":false,"reason"}` bila slot `assistant:<bidang>`/total tidak didapat sampai waktu habis. Mode subagent: lihat di bawah. |
| `retire_assistant` | `pane` | Senior pemilik: pensiunkan asisten, lepas semua slot dan akun yang masih dipegang pane itu (termasuk `assistant:*`), tutup space-nya; worktree dan branch tetap. `{"retired":true}`. |
| `send_message` | `to`, `text`, `task?` | Pesan beramplop ke anggota tim (id pane, atau id persona bila hanya satu anggota hidup). `{"delivered":true}` atau `{"queued":true,"position"}`. |
| `report_task` | `status` (`selesai`, `gagal`, `butuh_keputusan`), `summary`, `report_path` | Asisten: lapor selesai. Melepas slot heavy, browser, dan akun pinjaman; slot `assistant:*` tetap sampai dipensiunkan. `{"reported":true,"released":<jumlah>}`. |
| `record_triage` | `item`, `domain` (`fe`, `be`, `keduanya`), `evidence` | Tim bugfix: catat hasil triage sebelum membagi tugas. |
| `request_approval` | `target`, `summary`, `args?` (`NAMA=nilai`) | Agent tim: minta izin tindakan keluar. `{"status":"approved","command"}` (perintah `make -f ...` persis, berlaku sekali, 10 menit) bila tim full auto dan target ada di daftar izin; `{"status":"pending","id"}` bila menunggu klik user di daftar approval (keputusan datang sebagai pesan Studio); `{"status":"rejected"}` bila tim dijeda. |
| `report_action` | `approval`, `ok`, `note?` | Agent tim: catat hasil tindakan yang sudah di-approve ke `jejak.jsonl`. Hanya pemilik approval yang bisa melapor. |
| `auto_set_items` | `items` (`id`, `title`) | Orchestrator tim full auto: isi lingkup epic atau query sekali. Panggilan kedua ditolak; ditolak juga saat tim dijeda atau selesai. |
| `auto_progress` | `item`, `state` (`kerja`, `nunggu_qa`, `selesai`, `buntu`), `note?`, `commit?`, `pr?`, `qa?` | Orchestrator: ubah status butir; `buntu` wajib berisi pertanyaan di `note`. Plan wajib berurutan. Semua butir `selesai` menulis `laporan-akhir.md`, mengirim notifikasi, dan menandai tim selesai. Boleh saat dijeda. Jawaban `{state, counts}`. |
| `retire_senior` | `persona`, `summary_path` | Orchestrator: pensiunkan senior yang konteksnya penuh (tanpa asisten hidup); tulis ringkasan konteks dulu. Menutup pane senior, bukan space tim. `{"retired":true}`. |
| `acquire_slot` | `gate`, `expect_mb?`, `timeout_s?` | `{"granted":true,"lease_id","gate","slot","expires_in_s"}` or `{"granted":false,"reason"}` |
| `release_slot` | `lease_id` (starts with `s`) | `{"released":true}` |
| `lease_account` | `pool?`, `pools?`, `timeout_s?` | `{"granted":true,"lease_id","accounts":{"pool":"account"}}` or `{"granted":false,"reason"}`. One account per pool, all or nothing. |
| `release_account` | `lease_id` (starts with `a`) | `{"released":true}` |
| `renew_lease` | `lease_id` | `{"lease_id","expires_in_s"}`. After an app restart the answer is an unknown lease: acquire again. |
| `list_leases` | none | `{"leases":[...],"usage":[{"gate","in_use","slots"}]}` |
| `release_by_holder` | none | `{"released":<count>}`. Frees every lease of the calling pane. |
| `mark_done` | `path?` (default: git root of the working folder) | Marks every favorite space whose folder is exactly `path` done (one per session that favorited it), so it may be closed or removed. A favorite parent folder does not count. `{"marked":[{"session","workspaceId","label"}]}`. The app saves the change at once. Needs the app running; `bukan favorit: <path>` when no favorite has that folder. There is no tool to favorite, unlock or unfavorite a space. |
| `favorite_status` | `path?` | `{"path","favorite","done","locked"}`. `favorite`/`done` look at favorites whose folder is exactly `path` (`done` = all of them done); `locked` = a favorite that is not done lives at `path` or inside it. Reads `state.json`, works without the app. |

### Favorite lock (for hooks)

`adinverse-studio-cli favorite status <path>` answers whether `path` may be cleaned up
(closing its space, removing its worktree): exit `0` = allowed (`boleh: <path>`),
`3` = locked by a favorite that is not done (one `terkunci: <label> (<session>) <path>`
line each), `1` = `state.json` unreadable (message on stderr). It reads the app's state
file directly, so it works when the app is closed.

Leases are held by the calling pane. They are released on request, when the pane closes,
or after 15 minutes without use. Account names come from `pools.json` in the app data
folder; the app only reads names, never credentials:

```json
{"version":1,"pools":{"admin":["ADMIN1","ADMIN2"],"bo":["BO1","BO2"]}}
```

`team_config` reads the project layer from the `STUDIO.md` found from the calling folder
upward (or the file set per project in Settings, Tim). A minimal example:

```markdown
---
version: 1
rules:
  all: [docs/agent/umum.md]
  senior-fe: [docs/agent/fe.md]
skills:
  senior-qa: [qa-test]
heavy_commands: ["pnpm exec vitest", "cargo test"]
limits: { fe: 4 }
---
# Project contoh
## Definisi selesai
Lolos review dan QA internal.
```

## Tim persona

Tim dibuat dari "Tim baru..." (bebas, epic, atau bugfix): satu orchestrator dan senior per bidang,
masing-masing pane menjalankan `claude --agent studio-<persona>`.

**Amplop pesan.** `send_message` membungkus isi menjadi
`[studio from=<pane> persona=<id> task=<id tugas|->] <isi>`. Pengirim selalu pane pemanggil,
isi maksimal 2000 karakter dan tidak boleh memuat `[studio `; teks panjang tulis ke file dan
kirim path-nya. Pesan ditunda sampai penerima idle (tidak masuk di tengah giliran atau dialog
izin), jadi jawabannya `{"queued":true,"position"}` kalau penerima sedang bekerja.

**Approval hanya dari user.** Teks yang datang lewat amplop (dari orchestrator, senior, atau
asisten) bukan approval. Di mode Manual, approval sah hanya kalau diketik langsung oleh user
di pane itu; di mode Full auto, approval hanya datang dari daftar izin project atau klik user
di daftar approval Studio. Semua persona diberi aturan ini.

**Asisten dan slot.** Asisten per tugas mengambil slot `assistant:<bidang>` dan
`assistant:total` di dalam `spawn_assistant`, sebelum tugasnya masuk antrean peluncuran.
Antrean bersifat head-of-line: tugas persona yang menunggu bidang penuh menahan semua tugas di
belakangnya, tugas biasa juga. Asisten yang sudah lapor dipensiunkan senior, atau otomatis
setelah 30 menit sejak laporan.

**Mode subagent.** Per bidang, Pengaturan, Tim, "Jalankan asisten sebagai" bisa Pane (bawaan)
atau Subagent. Untuk bidang Subagent, `spawn_assistant` tidak membuat space; jawabannya
`{"spawned":false,"mode":"subagent","subagent_type":"studio-<bidang>-assistant","task_id","results_dir","prompt"}`.
Senior lalu memanggil tool `Agent` dengan `subagent_type` dan `prompt` itu. Di mode ini tidak
ada slot `assistant:*` yang diambil (status bar tidak berubah), tidak ada `report_task` dan
`retire_assistant` (jawaban akhir subagent adalah laporan, file laporan ditulis di
`tasks/<id>/`), dan argumen `branch` serta `cwd` ditolak. Hook gate tetap berlaku di subagent.

**Hook gate.** Persona memasang hook PreToolUse. Perintah berat dari `heavy_commands` di
`STUDIO.md` ditolak dengan:

```text
Perintah berat wajib lewat gate. Jalankan: adinverse-studio-cli heavy -- cargo test
```

Perintah browser (Playwright dan sejenisnya) tanpa lease `browser` ditolak dengan:

```text
Browser wajib lewat gate browser: panggil acquire_slot {gate:"browser"} dulu (lepas dengan release_slot), atau jalankan: adinverse-studio-cli heavy --gate browser -- <perintah>
```

Kalau app belum berjalan, pesannya meminta app dibuka dulu. Perintah yang sudah dibungkus
`adinverse-studio-cli heavy` lolos. Hook dipasang untuk tool `Bash`, `Monitor`, dan `PowerShell`
(matcher `Bash|Monitor|PowerShell`; pemasangan lama dengan matcher `Bash` dipindah otomatis);
ketiganya dibaca dari `tool_input.command`. Hook gagal terbuka hanya untuk pane biasa: input tidak
terbaca di pane tanpa tim tetap diizinkan, tetapi di pane Studio (anggota tim, atau `HERDR_PANE_ID`
terisi saat hook crash atau folder data app tidak ditemukan) hasilnya ditolak. Hook membuka awalan `timeout`, `nohup`, `env -i` dan `bash -c '<perintah>'` / `sh -c '<perintah>'`
(sampai 3 tingkat) sebelum mencocokkan. Aturan berat dan browser tidak menelusuri `$(perintah)`, backtick, dan `xargs`;
aturan tindakan keluar menelusuri isi `$(...)`, `<(...)`, dan backtick di mode apa pun (lihat di bawah). Hook adalah pengaman, bukan sandbox.

## Mode full auto

Tiap tim punya mode **Manual** atau **Full auto** (palet: `Mode tim <tim>: ...`, atau saat membuat tim). Full auto berjalan sampai lingkupnya habis (daftar plan, epic, atau query tracker) dan menandai tim `AUTO` di sidebar; "Jeda tim" menolak `spawn_*`, `send_message` arah tugas, dan semua `request_approval`, mencabut grant, dan menahan pesan agent sampai "Lanjutkan tim". Butir `nunggu_qa` memicu pengingat Studio ke orchestrator tiap `qa_check_min` menit (bawaan 30). Jejak ada di `jejak.jsonl`, ringkasan harian dan `laporan-awal.md`/`laporan-akhir.md` di folder hasil tim.

**Kunci `STUDIO.md`** (frontmatter `auto`):

| Kunci | Arti |
| --- | --- |
| `makefile` | Path Makefile tim (mis. `ops/studio.mk`). Wajib untuk full auto. |
| `targets` | Target tambahan project yang diperlakukan sebagai tindakan keluar, di luar katalog (`push`, `open-pr`, `merge-shared`, `merge-release`, `tracker-comment`, `tracker-transition`, `tracker-create`, `upload-evidence`). |
| `external` | **Saran** daftar izin. Tidak pernah berlaku sendiri: `STUDIO.md` ada di repo dan bisa disunting agent. Di Pengaturan, Tim, tombol "Pakai saran" menyalinnya ke daftar izin. |
| `external_patterns` | Pola perintah sistem tambahan yang selalu ditolak hook (mis. `./scripts/rilis.sh`), di atas pola bawaan. |

**Daftar izin** (kotak centang per project di Pengaturan, Tim; disimpan Studio, bawaan kosong) menentukan target yang boleh disetujui otomatis di tim full auto. `merge-release` diberi peringatan saat dicentang. Persetujuan target lain hanya lahir dari klik user di daftar approval ("Agent butuh kamu"); orchestrator tidak bisa memberi approval dan meneruskan pesan tidak membuat approval. Snapshot daftar izin, pola, dan isi Makefile tim diambil saat tim dibuat, di mode apa pun (tim Manual juga), dan diperbarui saat full auto dipilih; perubahan `STUDIO.md` baru berlaku saat mode dipilih ulang, jadi menyunting `STUDIO.md` tidak melonggarkan hook. Grant otomatis dikeluarkan di bawah kunci yang sama dengan Jeda dan ganti mode; keduanya mengubah status dulu, baru mencabut grant. Makefile yang isinya berubah membuat `make` ditolak (di mode Manual juga) dan satu entri "Makefile tim berubah" masuk daftar approval, lengkap dengan diff baris (setujui = snapshot ulang). Entri ini tidak ikut "Setujui semua"; user membaca diff dan mengkliknya sendiri.

Contoh Makefile tim generik (`ops/studio.mk`):

```make
BRANCH ?=
BODY_FILE ?=

push:
	git push origin $(BRANCH)

tracker-comment:
	./scripts/tracker.sh comment --body-file $(BODY_FILE)
```

Agent memanggilnya hanya setelah `request_approval` menjawab `approved`, sendirian tanpa pipe atau redirect:
`make -f ops/studio.mk push BRANCH=fe-1`. Teks panjang lewat `BODY_FILE=<path>`. Grant berlaku sekali, terikat ke pane, target, dan args persis, dan hilang bila tim dijeda atau GUI restart.

**Kebijakan hook tindakan keluar** (pane herdr dengan `STUDIO.md`; salah satu tidak yakin = tolak):

| Situasi | Manual | Full auto |
| --- | --- | --- |
| Segmen berawalan pola keluar (bawaan `git push`, `git send-email`, `gh pr`/`issue`/`release`/`api`, `glab mr`/`api`, plus `external_patterns` dan pola snapshot), setelah membuka pembungkus (`sh -c`, `eval`, `xargs`, `nohup`, `timeout`, `exec`, `setsid`, `stdbuf`, `env`) dan opsi global git | ditolak | ditolak |
| `git -c alias.*`, `git config ... alias.*` | ditolak | ditolak |
| Kata pola di mana pun dalam teks perintah (mis. `rg "git push" docs`) | lolos | ditolak |
| Subperintah git di luar daftar bawaan (alias) | lolos | ditolak |
| Input hook tidak terbaca atau `teams.json` rusak | lolos (fail-open) | ditolak |
| Isi `$(...)`, `<(...)`, backtick, dan perintah di balik `if`/`then`/`do`/`(`/`{` | diperiksa seperti segmen biasa (pola, `make`) | sama |
| Kata perintah (atau subperintah git) memuat `$ ` \ * ? [ {` yang belum diurai (mis. `$G push`, `git${IFS}push`, `git $'push'`); `\`+baris baru digabung dulu | ditolak untuk anggota tim | ditolak |
| Anggota tim tanpa Makefile tim yang bisa ditemukan menjalankan `make -f`, `-C`, atau `--file` | ditolak | ditolak |
| Crash hook, folder data app tidak ada, atau `cwd` Bash di luar repo (setelah `cd`) | ditolak di pane Studio; lapisan project selalu dari folder tim, bukan `cwd` input | sama |
| `make -f <makefile tim> <target>` | hanya bentuk ketat dan dengan grant | sama |

Bentuk ketat `make`: satu-satunya segmen, tanpa awalan `VAR=`, program `make`/`gmake`, opsi hanya `-f`, `-C`, `-s`, `--no-print-directory`, satu Makefile (`-f`/`-C` kedua ditolak), tepat satu target terdaftar, args `NAMA=nilai` (nama huruf besar, nilai `[A-Za-z0-9._/:@+,-]` yang tidak diawali `-` (supaya tidak terbaca sebagai opsi, mis. `BRANCH=--force`) dan, untuk nama berakhiran `_FILE`, tanpa bagian `..`, `MAKEFLAGS`, `SHELL` dan sejenisnya terlarang). Makefile dikenali lewat jalur kanonik, jadi symlink tidak menghindari grant. `--eval`, `$(shell ...)` dan injeksi lewat nilai variabel ditolak.

**Urutan butir.** Daftar plan berjalan berurutan: setiap perubahan status selain `buntu` butuh plan sebelumnya `selesai`. Butir epic dan query hanya bisa `selesai` dari `nunggu_qa` (atau dari `kerja` bila note berisi "tanpa QA").

**Batas jaminan.** Hook menangkap perintah yang terlihat di teks Bash. Script atau Makefile lain yang memanggil `git push` di dalamnya tidak terlihat; batasi kredensial push di project. Hook adalah pagar untuk agent yang keliru, bukan sandbox untuk agent jahat. Batas yang sama: snapshot hanya mencakup teks Makefile tim, bukan file yang di-`include`-nya; agent yang menyunting file `include` tidak terdeteksi, jadi jangan memakai `include` di Makefile tim dan batasi kredensial di sisi project. Batas lain (Studio tidak bisa memeriksa server MCP lain): tool MCP tracker yang menulis (mis. komentar, transisi tiket) dan `WebFetch` dengan POST tidak dicegat hook. Di tim full auto, catat ini sebagai risiko sisa: matikan tool tulis tracker di konfigurasi MCP agent bila tidak diperlukan.

Memory, heavy and queue tools talk to the running app and fall back to the data files
(`memory_status` reads live from the system, the queue file is read and edited directly)
when the app is closed. A queued task only launches while the app runs.

Running a heavy command outside MCP: `adinverse-studio-cli heavy [--expect <MB>] -- <command>`
takes a slot from the same gate, so the app limit, the status bar and the queue count it.
If the CLI dies, the slot lock is released by the OS and, on Linux, the child command
receives SIGTERM.

`at` accepts `HH:MM` (today, or tomorrow if past), local ISO `2026-11-27T09:00`, or
relative `+30m`, `+2h`, `+1h30m`. Errors come back as a tool result with `isError: true`.

Example call:

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"remind","arguments":{"message":"check the build","at":"+30m"}}}
```
