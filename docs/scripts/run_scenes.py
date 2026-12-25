"""Run the scenes of a how-to page, and keep what a terminal shows for them.

`scenes.py` holds the lines and `gen_samples.py` makes the seat they run on.
"""

from __future__ import annotations

import fcntl
import os
import pty
import re
import select
import struct
import subprocess
import termios
import time
from collections.abc import Callable
from pathlib import Path

from scenes import Page

# A line's output ends with its exit status between two of these bytes.
_MARK = "\x1e"
_STATUS = re.compile(rf"{_MARK}(\d+){_MARK}".encode())
_LINE_BUDGET_S = 120
_ANSI = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")


class Shell:
    """One bash on a terminal 80 columns wide.

    A line can use what the line above it set. Nothing answers a question a
    program asks: each line reads from /dev/null.
    """

    def __init__(self, env: dict[str, str], cwd: Path) -> None:
        self._screen, terminal = pty.openpty()
        fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        self._bash = subprocess.Popen(
            ["bash", "--noprofile", "--norc"],
            stdin=subprocess.PIPE,
            stdout=terminal,
            stderr=terminal,
            env=env,
            cwd=cwd,
            start_new_session=True,
        )
        os.close(terminal)

    def __enter__(self) -> Shell:
        return self

    def __exit__(self, *_: object) -> None:
        self._bash.kill()
        self._bash.communicate()
        os.close(self._screen)

    def run(self, line: str) -> tuple[int, str]:
        """The exit status of `line` and what it printed."""
        assert self._bash.stdin is not None
        self._bash.stdin.write(
            f"{{ {line}\n}} </dev/null; printf '\\036%d\\036' \"$?\"\n".encode()
        )
        self._bash.stdin.flush()
        deadline = time.monotonic() + _LINE_BUDGET_S
        seen = b""
        while (status := _STATUS.search(seen)) is None:
            left = deadline - time.monotonic()
            if left <= 0:
                raise SystemExit(f"run_scenes: `{line}` did not finish in {_LINE_BUDGET_S} s:\n{seen!r}")
            if select.select([self._screen], [], [], left)[0]:
                seen += os.read(self._screen, 8192)
        text = _ANSI.sub("", seen[: status.start()].decode("utf-8", "replace"))
        return int(status.group(1)), text.replace("\r\n", "\n").replace("\r", "")


class Names:
    """The names a page uses for ids that differ from run to run.

    A ticket is `demo-1`, `demo-2` and so on in the order the run names them.
    A memory or a message takes the next id of a fixed list, and so does the
    key a ballot is signed with.
    """

    _TICKET = re.compile(r"\bdemo-[a-z0-9]{4}\b")
    _MEMORY = re.compile(r"\b(?:([0-9a-f]{8})[0-9a-f]{24}|(?<=id )([0-9a-f]{8}))\b")
    _KEY = re.compile(r"(?<=with key )[0-9a-f]{12}(?=…)")
    _MEMORIES = ("a6ae2751", "f8b725a9", "3c91d0e4", "b75f1a28", "0d4e96c3", "92e8b16f")
    _KEYS = ("1ddea88a415e", "666df4ff7ce8", "67167b2f383e")
    _STANDIN = re.compile(rf"\bdemo-\d{{1,3}}\b|\b(?:{'|'.join(_MEMORIES)})\b")

    def __init__(self) -> None:
        self._shown: dict[str, str] = {}
        self._real: dict[str, str] = {}

    def _name(self, real: str, standin: Callable[[], str]) -> str:
        if real not in self._shown:
            name = standin()
            self._shown[real] = name
            self._real[name] = real
        return self._shown[real]

    def shown(self, text: str) -> str:
        """`text` with the page's names in place of the real ids."""

        def ticket(found: re.Match[str]) -> str:
            return self._name(found.group(), lambda: f"demo-{self._count('demo-') + 1}")

        def memory(found: re.Match[str]) -> str:
            whole, short = found.groups()
            name = self._name(whole or short, lambda: self._next(self._MEMORIES))
            return f"{name}…" if whole else name

        def key(found: re.Match[str]) -> str:
            return self._name(found.group(), lambda: self._next(self._KEYS))

        for pattern, name in ((self._TICKET, ticket), (self._MEMORY, memory), (self._KEY, key)):
            text = pattern.sub(name, text)
        return text

    def real(self, line: str) -> str:
        """`line` with the real ids in place of the page's names."""

        def lookup(found: re.Match[str]) -> str:
            name = found.group()
            if name not in self._real:
                raise SystemExit(f"run_scenes: nothing has printed {name} before `{line}`")
            return self._real[name]

        return self._STANDIN.sub(lookup, line)

    def _count(self, start: str) -> int:
        return sum(name.startswith(start) for name in self._real)

    def _next(self, names: tuple[str, ...]) -> str:
        """The first of `names` this page has not used."""
        for name in names:
            if name not in self._real:
                return name
        raise SystemExit(f"run_scenes: a page needs more names than {', '.join(names)}")


def run_page(page: Page, shell: Shell, settle: Callable[[str], str]) -> dict[str, str]:
    """Each scene of `page` as a console block, by its name.

    `settle` replaces what else differs from run to run, such as a date.
    """
    names = Names()

    def answer(line: str, refused: bool = False) -> str:
        status, text = shell.run(names.real(line))
        if (status != 0) != refused:
            raise SystemExit(f"run_scenes: `{line}` exited {status}:\n{text}")
        return names.shown(settle(text))

    blocks = {}
    for key, scene in page.scenes.items():
        for line in scene.before:
            answer(line)
        blocks[key] = "".join(
            f"$ {line}\n{answer(line, line in scene.refused)}" for line in scene.shown
        )
    return blocks
