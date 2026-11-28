# Spike: label `[auto]` di pane herdr

Dari `herdr api schema --json` dan `herdr pane report-metadata --help` (hanya baca, tanpa mengubah pane):

- Metode RPC ada: `pane.report_metadata`. Params wajib `pane_id` dan `source`; opsional `title`, `clear_title` (bool, bawaan false), `display_agent`, `clear_display_agent`, `agent`, `applies_to_source`, `state_labels`, `tokens`, `seq`, `ttl_ms`.
- Padanan CLI: `herdr pane report-metadata --source <ID> [--title <TEXT> | --clear-title] <PANE_ID>`.
- Keputusan: `apply_auto_label` memakai RPC lewat `HerdrApi` (jalur yang sama dengan panggilan herdr lain di Studio), tanpa CLI. `source` = `adinverse-studio`; `title` = `[auto] <label persona>[ · <task_id>]`; kembali ke Manual memakai `clear_title: true`.
- Galat (herdr lama tanpa metode ini, pane sudah tutup) diabaikan dan dicatat ke stderr; peluncuran dan ganti mode tidak boleh gagal karena label.
- Belum dicek terhadap tampilan herdr hidup (tidak ada session uji yang dibuat dalam spike ini); yang diverifikasi hanya nama metode dan bentuk params dari skema.
