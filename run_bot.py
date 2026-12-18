#!/usr/bin/env python3
"""Runs the compiled fluffs-and-rust binary (bot + website) and restarts it if it stops.

For hosts that only run Python. The VPS doesn't need Rust: build the binary on
your own machine and upload it next to this script (see README.md).

Settings come from .env next to this script; the Rust program reads it itself.
"""

import signal
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
BINARY = HERE / "fluffs-and-rust"

child = None
stopping = False


def stop(_signum, _frame):
    global stopping
    stopping = True
    if child and child.poll() is None:
        child.send_signal(signal.SIGINT)  # the binary shuts down cleanly on Ctrl-C


def main() -> int:
    global child
    if not BINARY.exists():
        print(f"[launcher] binary not found: {BINARY}", file=sys.stderr)
        return 1
    BINARY.chmod(BINARY.stat().st_mode | 0o111)  # uploads often drop the +x bit

    signal.signal(signal.SIGINT, stop)
    signal.signal(signal.SIGTERM, stop)

    delay = 5
    while not stopping:
        print("[launcher] starting", flush=True)
        started = time.monotonic()
        # cwd=HERE so the binary finds .env, www/ and data/ next to it.
        child = subprocess.Popen([str(BINARY)], cwd=HERE)
        code = child.wait()
        if stopping:
            break
        if time.monotonic() - started > 60:
            delay = 5  # it ran for a while, so this isn't a crash loop
        print(f"[launcher] exited with code {code}; restarting in {delay}s", flush=True)
        time.sleep(delay)
        delay = min(delay * 2, 60)

    print("[launcher] stopped", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
