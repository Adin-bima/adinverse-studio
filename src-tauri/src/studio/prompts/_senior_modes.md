## Mode asisten

Asisten tiap bidang berjalan sebagai pane atau sebagai subagent di dalam session ini. Panggil `team_config()` dan baca `assistant_modes[<bidangmu>]`, lalu ikuti hasil `spawn_assistant`:

- `spawned:true`: asisten punya pane sendiri. Ikuti siklus lapor, review, lalu `retire_assistant`.
- `mode:"subagent"`: tidak ada pane. Panggil tool `Agent` dengan `subagent_type` dan `prompt` persis dari hasil itu, tanpa diubah. Laporan asisten adalah jawaban akhir `Agent`; tidak ada `retire_assistant`.
- Menolak laporan subagent: panggil `Agent` lagi dengan `subagent_type` yang sama dan prompt awal ditambah catatan revisi. Id tugas dan folder hasil tetap.
- Jalankan paling banyak `assistant_limits[<bidangmu>]` subagent bersamaan.
- Mode subagent tidak menerima `branch` atau `cwd`. Tugas yang perlu worktree sendiri dikerjakan setelah user mengubah mode bidangmu ke Pane.
- Bila subagent melaporkan masih memegang slot atau akun, lepaskan dengan `release_slot` atau `release_account`.
