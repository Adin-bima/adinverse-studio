# MCP server

`herdr-shell mcp` is a small MCP server over stdio (newline-delimited JSON-RPC 2.0). It
starts no window and no webview, so each agent session can spawn its own copy cheaply.
Register the console binary `herdr-shell-cli` (next to the app: `/usr/bin` on Linux,
`Contents/MacOS` on macOS, the install folder on Windows); it is much lighter than the GUI
binary. The tray item picks it on every OS. AppImage: put `herdr-shell-cli` next to the
`.AppImage` file, otherwise the AppImage itself is registered (heavier) and the tray
notification says so. Linux and macOS fall back to the GUI binary when the CLI is missing;
Windows needs `herdr-shell-cli.exe` (`herdr-shell.exe` has no stdio).

Reminders go through the running app when it is open and fall back to the data file
otherwise. `notify` needs the app on macOS and Windows; on Linux it can notify directly.
The reminder remembers the agent pane from `HERDR_SESSION`, `HERDR_WORKSPACE_ID`,
`HERDR_TAB_ID` and `HERDR_PANE_ID`, so clicking the notification opens that pane.

## Setup

Claude Code (also in the tray: "Pasang MCP ke Claude Code"):

```
claude mcp add --scope user herdr-shell -- /path/to/herdr-shell mcp
```

Codex, in `~/.codex/config.toml`:

```toml
[mcp_servers.herdr-shell]
command = "/path/to/herdr-shell"
args = ["mcp"]
```

Any other client:

```json
{"mcpServers":{"herdr-shell":{"command":"/path/to/herdr-shell","args":["mcp"]}}}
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
| `queue_task` | `title`, `prompt`, `session?`, `cwd?`, `branch?`, `agent?` | the queued task. Launched as a coding agent in a new space (or worktree when `branch` is set) once memory allows. Session and folder default to the calling pane. |
| `list_queue` | none | `{"tasks":[...]}` with status queued, launching, running, done, failed, cancelled |
| `cancel_task` | `id` | `{"id","cancelled":true}`. A running task is stopped in its pane. |

Memory, heavy and queue tools talk to the running app and fall back to the data files
(`memory_status` reads live from the system, the queue file is read and edited directly)
when the app is closed. A queued task only launches while the app runs.

Running a heavy command outside MCP: `herdr-shell-cli heavy [--expect <MB>] -- <command>`
takes a slot from the same gate, so the app limit, the status bar and the queue count it.
If the CLI dies, the slot lock is released by the OS and, on Linux, the child command
receives SIGTERM.

`at` accepts `HH:MM` (today, or tomorrow if past), local ISO `2026-11-27T09:00`, or
relative `+30m`, `+2h`, `+1h30m`. Errors come back as a tool result with `isError: true`.

Example call:

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"remind","arguments":{"message":"check the build","at":"+30m"}}}
```
