#!/usr/bin/env python3
"""Herdr socket helper (stdlib only).

  probe.py call <session> <method> [params-json]   one request, print result JSON
  probe.py sub  <session> <seconds> [params-json]  events.subscribe, print lines
  probe.py layout <session>                        pane.layout, compact summary
  probe.py agents <session>                        agent.list, print result JSON
"""
import json
import os
import socket
import sys
import time


def sock_path(session):
    return os.path.expanduser(f"~/.config/herdr/sessions/{session}/herdr.sock")


def _connect(session, timeout=10.0):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    s.connect(sock_path(session))
    return s


def call(session, method, params=None, req_id="probe-1"):
    s = _connect(session)
    try:
        req = {"id": req_id, "method": method, "params": params or {}}
        s.sendall((json.dumps(req) + "\n").encode())
        buf = b""
        while b"\n" not in buf:
            chunk = s.recv(65536)
            if not chunk:
                break
            buf += chunk
        return json.loads(buf.split(b"\n", 1)[0])
    finally:
        s.close()


def subscribe(session, params, seconds):
    s = _connect(session, timeout=1.0)
    s.sendall((json.dumps({"id": "probe-sub", "method": "events.subscribe",
                           "params": params}) + "\n").encode())
    end = time.time() + seconds
    buf = b""
    try:
        while time.time() < end:
            try:
                chunk = s.recv(65536)
            except socket.timeout:
                continue
            if not chunk:
                break
            buf += chunk
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                if line:
                    yield json.loads(line)
    finally:
        s.close()


def main(argv):
    if len(argv) < 4:
        print(__doc__)
        return 2
    mode, session = argv[1], argv[2]
    if mode == "call":
        params = json.loads(argv[4]) if len(argv) > 4 else {}
        print(json.dumps(call(session, argv[3], params), indent=2))
        return 0
    if mode == "sub":
        params = json.loads(argv[4]) if len(argv) > 4 else {}
        for ev in subscribe(session, params, float(argv[3])):
            print(json.dumps(ev))
        return 0
    if mode == "layout":
        r = call(session, "pane.layout", {}).get("result", {})
        print(json.dumps(r, indent=2))
        return 0
    if mode == "agents":
        print(json.dumps(call(session, "agent.list", {}), indent=2))
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
