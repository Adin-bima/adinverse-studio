# Spike: peluncuran persona di herdr (protokol 19)

Dari `herdr api schema --json` (hanya baca, tanpa membuat pane):

- `agent.start` menerima `args: [string]`.
- `workspace.create` dan `pane.split` menerima `env: {string: string}`; `worktree.create` tidak.
  `CLAUDE_CONFIG_DIR` dipasang lewat `env` untuk pane yang dibuat kedua panggilan itu.
- `pane.split` params: `direction` (`right` | `down`), `target_pane_id`, `cwd`, `env`, `focus`, `ratio`, `workspace_id`.
- Skema tidak menyebut bentuk balasan `pane.split`; hasil bertipe `pane_info` membawa `pane.pane_id`.
  `team::launch::new_pane_id` membaca `pane.pane_id`, lalu `pane_id`, dan gagal bila keduanya tidak ada.
  Belum dicek terhadap sesi herdr hidup.
