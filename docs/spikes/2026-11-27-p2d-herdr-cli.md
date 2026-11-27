# P2d spike: how the herdr CLI selects a session

Read-only commands only (`herdr workspace list`, `herdr pane list`), run from a pane of
session A against the already running session B. No session was created, stopped or changed.

| Invocation (from a pane of A, which exports both variables) | Result |
| --- | --- |
| `herdr workspace list` | lists A's spaces |
| `HERDR_SOCKET_PATH=<socket of B> herdr workspace list` | lists B's spaces |
| `HERDR_SOCKET_PATH=<socket of B> herdr pane list` | lists B's panes |
| `HERDR_SESSION=B herdr workspace list` (A's `HERDR_SOCKET_PATH` still set) | lists A's spaces: the socket variable wins |
| `env -u HERDR_SOCKET_PATH HERDR_SESSION=B herdr workspace list` | lists B's spaces |

`HERDR_SESSION` only takes effect when `HERDR_SOCKET_PATH` is absent. Panes of a session
export `HERDR_SOCKET_PATH`, so a reference pasted into an agent must set the socket
variable to reach another session.

SESSION_SELECT = socket-env

`sessionPrefix` therefore emits `HERDR_SOCKET_PATH=<quoted socket> `.
