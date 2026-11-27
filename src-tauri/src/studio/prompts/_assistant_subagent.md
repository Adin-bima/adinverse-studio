## Bila berjalan sebagai subagent

Bila prompt yang kamu terima memuat baris `Mode: subagent`, kamu berjalan di dalam session senior, bukan di pane sendiri. Tool Studio yang kamu panggil tercatat atas nama senior, jadi:

- Jangan panggil `team_config()`, `report_task`, `send_message`, atau tool `Agent`.
- Pakai `Folder hasil` dan `Aturan project` dari prompt. Baca dokumen aturan yang tercantum.
- Gate `heavy`, browser, dan akun tetap wajib seperti biasa.
- Sebelum selesai, lepas slot browser (`release_slot`) dan akun (`release_account`) yang kamu pegang.
- Jawaban akhirmu adalah laporan sesuai kontrak laporan; detail panjang tulis ke folder hasil.
