"""Record a local WotLK replay. Edit walkthrough() to change the demo keys and pacing."""

import argparse
import fcntl
import math
import os
import pty
import re
import select
import struct
import subprocess
import tempfile
import termios
import time
from contextlib import contextmanager
from pathlib import Path

import pyte

COLUMNS, ROWS = 154, 36
UP, DOWN, RIGHT, LEFT = "\x1b[A", "\x1b[B", "\x1b[C", "\x1b[D"
HOME, ESC = "\x1b[H", "\x1b"
UNSAFE = re.compile(
    r"(?:\d{1,3}\.){3}\d{1,3}|(?:[0-9a-f]{1,4}:){4}|::|connected to|"
    r"password|account|client_ip|auth_session|logon|session_key|realm_list",
    re.IGNORECASE,
)


class Terminal:
    def __init__(self, fd):
        self.fd = fd
        self.screen = pyte.Screen(COLUMNS, ROWS)
        self.stream = pyte.ByteStream(self.screen)

    def send(self, keys="", wait=0.16):
        if keys:
            os.write(self.fd, keys.encode())
        deadline = time.monotonic() + wait
        while (timeout := deadline - time.monotonic()) > 0 and select.select([self.fd], [], [], timeout)[0]:
            data = os.read(self.fd, 65536)
            if not data:
                raise RuntimeError("Terminal closed during replay")
            self.stream.feed(data)

    def until(self, text, timeout=5):
        deadline = time.monotonic() + timeout
        while text not in "\n".join(self.screen.display):
            if time.monotonic() > deadline:
                raise RuntimeError(f"Replay did not reach {text!r}")
            self.send(wait=0.05)


@contextmanager
def replay(binary):
    # No personal config, world login or external server. Only use the bundled fixture.
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "replay"
        folder.mkdir()
        fixture = Path(__file__).with_name("world.log").read_text()
        if UNSAFE.search(fixture):
            raise RuntimeError("Unexpected address or login data in the demo fixture")
        (folder / "world.log").write_text(fixture)
        (folder / "replay.toml").write_text(
            '[replay]\nworld_log_path = "replay/world.log"\nopcodes = []\ndedup = false\nrealtime = true\n'
        )
        env = dict(
            HOME=tmp, XDG_CONFIG_HOME=tmp, TENTACLI_CONFIG_DIR=tmp,
            TERM="xterm-256color", COLORTERM="truecolor", LC_ALL="C.UTF-8",
        )
        master, slave = pty.openpty()
        try:
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLUMNS, 0, 0))
            client = subprocess.Popen([binary], stdin=slave, stdout=slave, stderr=slave, cwd=tmp, env=env)
        finally:
            os.close(slave)
        try:
            yield Terminal(master)
        finally:
            if client.poll() is None:
                os.write(master, b"q")
                try:
                    client.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    client.terminate()
                    client.wait(timeout=3)
            os.close(master)


def walkthrough(term):
    """Capture cells first so image encoding speed cannot affect the replay."""
    frames = []

    def shot(keys, ms, expect="", name="", wait=0.13):
        term.send(keys, wait)
        if expect:
            term.until(expect)
        text = "\n".join(term.screen.display)
        if UNSAFE.search(text) or re.search(r"\[FAIL\]:[1-9]", text):
            raise RuntimeError(f"Refusing to publish frame {len(frames) + 1}")
        cells = tuple(tuple(term.screen.buffer[y][x] for x in range(COLUMNS)) for y in range(ROWS))
        frames.append((cells, caption, shortcut, ms, name))

    caption, shortcut = "Browse the packet log", "↑ ↓"
    shot("", 950, '"spline_id": 86', "01-packets")
    shot(UP, 350, '"Health": 41')
    shot(UP, 550, '"movement_flags"')
    shot(DOWN, 300)
    shot(DOWN, 400, '"spline_id": 86')

    caption, shortcut = "Trace a JSON field to its bytes", "→ ↑ ↓"
    shot(RIGHT, 500, " guid ")
    shot(DOWN * 2, 450, " start_point ")
    shot(RIGHT, 500, "start_point/x")
    shot(DOWN, 700, "start_point/y", "02-fields")
    caption, shortcut = "Filter by GUID and pin the object", "F"
    shot(LEFT + UP * 2, 600, "Filter packets")
    shot("f", 1100, "FILTER  0xF130003BAA0000A1", "03-filter")
    caption, shortcut = "Follow the same NPC across packets", "↑ →"
    shot(UP, 550, '"Health": 41')
    shot(RIGHT + DOWN + RIGHT * 2 + DOWN * 2 + RIGHT * 2, 1100, "unit_fields/Health", "04-health")

    caption, shortcut = "Explore nearby objects", "O"
    shot("o", 1350, "1 pinned", "05-viewer")
    caption, shortcut = "Browse by object type", "← →"
    shot(RIGHT, 400, "1 / 2")
    shot(RIGHT, 400, "1 / 3")
    shot(RIGHT, 800, "1 / 6")

    caption, shortcut = "Inspect the pinned NPC", "Tab"
    shot("\t", 800, "Current state")
    caption, shortcut = "Scroll through the current state", "↓"
    shot(DOWN * 4, 300, "5–22")
    shot(DOWN * 4, 600, "9–26", "06-state")
    caption, shortcut = "Track movement and health changes", "Home"
    shot(HOME, 400, "1–18")
    shortcut = ""
    shot("", 550, "41 → 36")
    shot("", 350, wait=0.38)
    shot("", 650, "36 → 32")
    shot("", 350, wait=0.35)
    shot("", 850, "32 → 28", "07-observer")
    shot("", 450, "28 → 24")
    shot("", 650, "24 → 17")
    caption, shortcut = "Scroll back through changes", "Enter ↓"
    shot("\r", 450, "› History")
    shot(DOWN * 2, 350, "3–")
    shot(DOWN * 2, 700, "5–", "08-history")
    caption, shortcut = "Return to the packet log", "Esc"
    shot(ESC, 450, "Clear filter")
    shot(ESC, 800, "LOG OUTPUT")
    return frames


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("--speed", type=float, default=1.0, help="Playback speed multiplier")
    parser.add_argument("--output", type=Path, help="Output directory (default: build directory)")
    args = parser.parse_args()
    if not math.isfinite(args.speed) or args.speed <= 0:
        parser.error("--speed must be positive and finite")

    from render import export

    with replay(args.build.resolve() / "tentacli") as term:
        frames = walkthrough(term)
    export(frames, args.output or args.build, args.speed)


if __name__ == "__main__":
    main()
