# Kunci favorit: space favorit tidak bisa dibersihkan sebelum selesai

Tanggal: 2026-12-08. Status: disetujui.

## Maksud

Space favorit (spec awal poin 20) sudah tampil paling atas di sidebar. Yang belum ada: jaminan bahwa space favorit yang kerjanya belum selesai tidak ikut ditutup atau dihapus saat cleanup. Agent yang mengerjakan space itu yang memberi tahu kapan kerjanya selesai. Aturan yang menahan agent (hook) dibuat terpisah nanti; fitur ini menyediakan status dan perintah yang akan dipakai hook itu.

## Tujuan

- Favorit punya status **aktif** (terkunci) atau **selesai**.
- GUI menolak menutup space / menghapus worktree favorit yang masih aktif.
- Agent bisa menandai favoritnya selesai lewat MCP.
- Hook nanti bisa bertanya "path ini boleh dibersihkan?" lewat CLI, juga saat app tidak berjalan.
- Status terlihat sekilas di sidebar.

## Bukan tujuan

- Hook yang memblokir `herdr worktree remove` / `herdr workspace close` (dibuat nanti).
- Rilis.
- Favorit session (tidak berubah).

## Anti-tujuan

- Agent bisa membuka kuncinya sendiri selain lewat "selesai" (mis. menghapus favorit lewat MCP).
- User terkunci keluar: user selalu bisa membuka kunci dari GUI.

## Pendekatan

- **A (dipilih):** status menumpang di data favorit yang sudah ada (`favoriteSpaces` di `state.json`). Satu sumber untuk GUI, MCP, dan CLI.
- B: file penanda di worktree (`.adin/favorite`). Ditolak: bisa ter-commit atau hilang oleh `git clean`, GUI harus membaca per worktree.
- C: metadata di herdr. Ditolak: herdr tidak punya metadata kustom; butuh fork/upstream.

## Desain

### Data

`FavSpace` (Rust `app/persist.rs`, TS `lib/api.ts`) dapat field `done: boolean`, lenient: tidak ada / bukan boolean = `false`. Ditulis hanya bila `true` (entri lama tidak berubah bentuk). Favoritkan = `done: false`.

Frontend tetap satu-satunya penulis `state.json` selama app berjalan.

### Simbol (GUI)

- Favorit aktif: bintang terisi + gembok kecil, di item space dan di bagian Favorit.
- Favorit selesai: gembok diganti centang.
- Ikon dari `@hugeicons/core-free-icons` (pilihan ikon persisnya urusan builder).
- Teks sr-only mengikuti: ", favorit, terkunci" / ", favorit, selesai".

### Kunci di GUI

Untuk favorit aktif:

- Menu satuan: "Tutup space" dan "Hapus worktree…" nonaktif, tooltip/keterangan `Favorit belum selesai`.
- Menu massal: "Tutup N space" / "Hapus N worktree…" nonaktif bila ada satu pun favorit aktif di pilihan; keterangan menyebut namanya.
- `QueuePanel` "Tutup space" ikut dicek.
- Penjaga juga di fungsi aksinya (bukan hanya menu), supaya jalur lain (shortcut, palet) tidak lolos.

Menu space favorit dapat "Tandai selesai" / "Tandai belum selesai". "Hapus dari favorit" tetap selalu bisa (user membuka kunci).

### MCP (agent)

Tool baru:

- `mark_done { path? }`: menandai favorit selesai. `path` default = root git dari cwd proses MCP (`git rev-parse --show-toplevel`), fallback cwd. Lewat control socket ke app; app meneruskan ke frontend, frontend `updatePrefs`. App tidak berjalan → error jelas (pola `NOT_RUNNING_MESSAGE`). Bukan favorit → error `bukan favorit`.
- `favorite_status { path? }`: `{ favorite, done, locked }`, baca `state.json` langsung.

Tidak ada tool untuk memfavoritkan, membuka kunci, atau menghapus favorit.

### CLI (untuk hook)

`adinverse-studio-cli favorite status <path>`:

- Baca `state.json` langsung (read-only), tidak butuh app berjalan.
- **Terkunci** bila ada favorit dengan `done: false` yang `path`-nya sama dengan `<path>` atau berada di dalamnya (menghapus folder induk ikut menghapus favorit). Path dinormalisasi (canonicalize bila ada, kalau tidak dibersihkan secara leksikal).
- Exit `0` = boleh dibersihkan, `3` = terkunci (stdout: nama favorit + session), `1` = error (state tidak terbaca). Hook memutuskan sendiri perlakuan error.
- Favorit tanpa `path` (entri lama sebelum path dicatat) tidak bisa dicocokkan; diabaikan oleh CLI (frontend mengisi path pada kecocokan pertama).

### Yang tetap

- Space favorit yang ditutup dari luar GUI tetap hilang dari favorit (`pruneFavorites`), sama seperti sekarang.
- Urutan bagian Favorit tidak berubah.

## Keputusan builder (diperbolehkan)

- Bentuk frame control socket dan event ke frontend.
- Ikon persis, tata letak gembok/centang.
- Nama subcommand internal selain `favorite status`.

## Pengujian

- Rust: parse lenient `done`, serialisasi tanpa `done` saat false, pencocokan path CLI (sama, di dalam, di luar, tanpa path), exit code.
- TS: helper kunci (`isLocked`, pilihan massal), menu nonaktif, toggle done.
- MCP: `mark_done` lewat control (app jalan / tidak), `favorite_status`.
- Manual: tandai favorit, coba tutup/hapus (ditolak), `mark_done` dari agent, tutup berhasil.
