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
| `acquire_slot` | `gate`, `expect_mb?`, `timeout_s?` | `{"granted":true,"lease_id","gate","slot","expires_in_s"}` or `{"granted":false,"reason"}` |
| `release_slot` | `lease_id` (starts with `s`) | `{"released":true}` |
| `lease_account` | `pool?`, `pools?`, `timeout_s?` | `{"granted":true,"lease_id","accounts":{"pool":"account"}}` or `{"granted":false,"reason"}`. One account per pool, all or nothing. |
| `release_account` | `lease_id` (starts with `a`) | `{"released":true}` |
| `renew_lease` | `lease_id` | `{"lease_id","expires_in_s"}`. After an app restart the answer is an unknown lease: acquire again. |
| `list_leases` | none | `{"leases":[...],"usage":[{"gate","in_use","slots"}]}` |
| `release_by_holder` | none | `{"released":<count>}`. Frees every lease of the calling pane. |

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
