#!/usr/bin/env python3
"""Check that changelog fragments and the drafted changelog keep the wrap.

Each fragment in changelog.d must pass
`snapper --check -w 70 -f markdown`.
The towncrier draft must pass `snapper --check -w 72 -f markdown`, since
towncrier puts each fragment under a bullet and indents its later lines
by two spaces.
Sample fragments with pull request numbers then cover the link lines of
scripts/changelog-template.md: one link, two links on one entry, a
sublist at two and at zero spaces, a plus sublist, and ordered lists.
Three ordered samples open on a wrapped item, with `1.`, `1)` and `10.`.
The `1)` entry carries two links and the `10.` entry none.
Three more open on a wrapped `-`, `*` and `+` item, again with one, two
and no links.

    python3 scripts/changelog-wrap-check.py
    python3 scripts/changelog-wrap-check.py --template PATH

It needs towncrier 26.9.0 and snapper 0.12.0 (snapper-fmt on PyPI).
The `--snapper` and `--towncrier` options name other binaries, and
`--template` renders the samples with another template.
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKIP = {".gitignore", ".gitkeep", ".keep", "readme", "readme.md", "readme.rst"}

SAMPLES = {
    "999.bugfix.md": "The pack writer now waits on the claim graph before it answers a\nsitting, so a stalled tracker no longer leaves the sitting without a\nline that says what it waits on.\nA second sentence ends here with a long tail of words to fill.\n",
    "1000.feature.md": "`ljos finish` keeps the claim when the close fails.\nIt says so.\n",
    "1001.feature.md": "`ljos finish` keeps the claim when the close fails.\nIt says so.\n",
    "1002.bugfix.md": "The hook now names the two waits it gave up on:\n\n  - the claim wait, which the tracker sets;\n  - the push wait, which the pack sets.\n",
    "1003.bugfix.md": "The hook now names the two waits it gave up on:\n\n- the claim wait, which the tracker sets;\n- the push wait, which the pack sets.\n",
    "1004.feature.md": "1. Alpha.\n2. Beta.\n",
    "1005.feature.md": "`ljos sitting` runs three steps in order:\n\n1. It reads the blockers.\n2. It claims the issue.\n10. It prints the recall.\n",
    "1006.feature.md": "1. `ljos sitting` reads the blockers before it claims the issue, so a\n   stalled tracker shows up in the first line it prints.\n2. It claims the issue.\n",
    "1007.bugfix.md": "1) The hook now names the claim wait and the push wait it gave up on,\n   so a stalled run says which side to look at.\n2) It exits with the code of the first wait.\n",
    "1008.bugfix.md": "1) The hook now names the claim wait and the push wait it gave up on,\n   so a stalled run says which side to look at.\n2) It exits with the code of the first wait.\n",
    "1009.bugfix.md": "The hook now names the two waits it gave up on:\n\n  + the claim wait, which the tracker sets;\n  + the push wait, which the pack sets.\n",
    "+ordered-ten.feature.md": "10. The pack now keeps the tenth step of a sitting in the recall line,\n    so a long sitting still shows where it stopped.\n11. It prints the recall.\n",
    "1010.bugfix.md": "- The hook now names the claim wait and the push wait it gave up on,\n  so a stalled run says which side to look at.\n- It exits with the code of the first wait.\n",
    "1011.feature.md": "* `ljos sitting` reads the blockers before it claims the issue, so a\n  stalled tracker shows up in the first line it prints.\n* It claims the issue.\n",
    "1012.feature.md": "* `ljos sitting` reads the blockers before it claims the issue, so a\n  stalled tracker shows up in the first line it prints.\n* It claims the issue.\n",
    "+plus-list.feature.md": "+ The pack now keeps the tenth step of a sitting in the recall line,\n  so a long sitting still shows where it stopped.\n+ It prints the recall.\n",
}


FORMAT_FLAG = ("-f", "markdown")


def snapper_ok(snapper: str, width: int, path: Path) -> bool:
    run = subprocess.run(
        [snapper, "--check", "-w", str(width), *FORMAT_FLAG, str(path)],
        capture_output=True,
        text=True,
    )
    return run.returncode == 0


def missing_markdown_flag(path: Path) -> int:
    need = " ".join(FORMAT_FLAG)
    bad = 0
    for line in path.read_text(encoding="utf-8").splitlines():
        for span in line.split("`")[1::2]:
            head, _, argument = span.partition(" ")
            if head == "snapper" and argument and need not in span:
                print(f"{path.name}: {span}")
                bad += 1
    return bad


def draft(towncrier: str, root: Path, version: str) -> str:
    run = subprocess.run(
        [towncrier, "build", "--draft", "--version", version, "--date", "2026-01-01"],
        cwd=root,
        capture_output=True,
        text=True,
        check=True,
    )
    lines = run.stdout.splitlines(keepends=True)
    start = next((i for i, line in enumerate(lines) if line.startswith("## ")), 0)
    return "".join(lines[start:])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--snapper", default="snapper")
    parser.add_argument("--towncrier", default="towncrier")
    parser.add_argument("--template", type=Path)
    args = parser.parse_args()

    config = tomllib.loads((ROOT / "towncrier.toml").read_text(encoding="utf-8"))
    tool = config["tool"]["towncrier"]
    template = args.template or ROOT / tool["template"]
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))[
        "workspace"
    ]["package"]["version"]
    bad = 0
    bad += missing_markdown_flag(ROOT / "CONTRIBUTING.md")

    fragments = sorted(
        p for p in (ROOT / tool["directory"]).iterdir()
        if p.is_file() and p.name.lower() not in SKIP
    )
    wide = [p.name for p in fragments if not snapper_ok(args.snapper, 70, p)]
    bad += bool(wide)
    print(f"fragments at -w 70: {len(fragments) - len(wide)} pass, {len(wide)} fail")
    for name in wide:
        print(f"  {name}")

    with tempfile.TemporaryDirectory() as work:
        body = Path(work) / "draft.md"
        body.write_text(draft(args.towncrier, ROOT, version), encoding="utf-8")
        ok = snapper_ok(args.snapper, 72, body)
        bad += not ok
        print(f"tree draft at -w 72: {'pass' if ok else 'FAIL'}")

    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        shutil.copy(ROOT / "towncrier.toml", root / "towncrier.toml")
        (root / tool["template"]).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(template, root / tool["template"])
        (root / tool["filename"]).write_text(
            "# Changelog\n\n" + tool["start_string"], encoding="utf-8"
        )
        samples = root / tool["directory"]
        samples.mkdir()
        for name, text in SAMPLES.items():
            (samples / name).write_text(text, encoding="utf-8")
        wide = [n for n in SAMPLES if not snapper_ok(args.snapper, 70, samples / n)]
        bad += bool(wide)
        body = root / "draft.md"
        body.write_text(draft(args.towncrier, root, "0.0.0"), encoding="utf-8")
        ok = snapper_ok(args.snapper, 72, body)
        bad += not ok
        print(
            f"sample draft at -w 72 ({len(SAMPLES)} fragments, {len(wide)} over -w 70): "
            f"{'pass' if ok else 'FAIL'}"
        )
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
