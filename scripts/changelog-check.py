#!/usr/bin/env python3
"""Fail when the changelog does not match the version bump it ships under.

CHANGELOG.md says a minor bump is a feature and a patch is a fix. Nothing
tied the two together: towncrier puts every `feature` fragment in a
"Features" section whatever version `towncrier build --version` is given,
so v0.45.4, a patch, shipped a Features section of eight entries. This
reads the workspace version, the changelog and the pending fragments and
checks:

1. A release whose patch number is not 0 has no "Features" or "Removals"
   section. A feature or a removal needs a minor bump.
2. When the workspace version is a patch that has no section in the
   changelog yet (the release is being prepared and `towncrier build` has
   not run), no `feature` or `removal` fragment is waiting. Move the
   fragment to the next minor bump, or retype it.
3. One release section, or the pending fragments together, does not state
   the same change twice: the same bullet twice, or the same RUSTSEC, GHSA
   or CVE advisory in two bullets. v0.45.4 said url 2.5.9 twice, once under
   Fixes and once under Miscellaneous, from two fragments for one bump.
4. `CITATION.cff` `version` and `date-released` match the newest released
   heading in `CHANGELOG.md`, that heading's version and its date. The
   newest heading is the highest version. A release that moves the heading
   and leaves the citation on the previous version or date fails here.

Releases up to and including BASELINE shipped before this check and are not
held to rule 1. Many of them, 0.45.4 among them, have a Features section
under a patch number, and they are tagged. BASELINE does not move.

    python3 scripts/changelog-check.py
    python3 scripts/changelog-check.py --selftest

Run it from the checkout root.
"""

from __future__ import annotations

import re
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# The last release made before this check. Not to be moved.
BASELINE = (0, 45, 4)

MINOR_ONLY = ("Features", "Removals")
FRAGMENT_MINOR_ONLY = ("feature", "removal")
HEADING = re.compile(r"^## (\d+)\.(\d+)\.(\d+) \(([^)]*)\)")
CITATION_VERSION = re.compile(r'^version:\s*"([^"]+)"\s*$', re.M)
CITATION_DATE = re.compile(r"^date-released:\s*(\S+)\s*$", re.M)
SECTION = re.compile(r"^### (.+?)\s*$")
ADVISORY = re.compile(r"\b(RUSTSEC-\d{4}-\d{4}|GHSA(?:-[0-9a-z]{4}){3}|CVE-\d{4}-\d{4,})\b", re.I)


def compile_fragment() -> re.Pattern[str]:
    with open(ROOT / "towncrier.toml", "rb") as handle:
        loaded = tomllib.load(handle)
    entries = loaded["tool"]["towncrier"]["type"]
    names = [entry["directory"] for entry in entries]
    kind = "|".join(re.escape(name) for name in names)
    return re.compile(
        rf"^(?P<issue>.*)\.(?P<type>{kind})(?:\.\d+)?(?:\..*)?\Z",
        re.DOTALL,
    )


# `FRAGMENT` ends with `\Z`. `fullmatch` covers the whole
# file name. The type is the rightmost `.`-separated part
# that equals a `directory` value in `towncrier.toml` and
# has a part before it. A counter and a suffix may follow
# that part. A trailing newline stays on the last part, so
# `123.feature.bugfix\n` is a `feature` fragment and
# `123.feature\n` is unread. An empty issue matches. A
# newline in the issue matches. `.feature.rst` and
# `123.feature` are `feature` fragments.
# `123.feature.bugfix.md` is a `bugfix` fragment.
FRAGMENT = compile_fragment()


def parse_changelog(text: str):
    """Releases as (name, (major, minor, patch), date, {section: [bullet, ...]}), file order."""
    releases = []
    section = None
    for line in text.splitlines():
        heading = HEADING.match(line)
        if heading:
            major, minor, patch, date = heading.groups()
            releases.append(
                (f"{major}.{minor}.{patch}", (int(major), int(minor), int(patch)), date, {})
            )
            section = None
            continue
        if not releases:
            continue
        found = SECTION.match(line)
        if found:
            section = found.group(1)
            releases[-1][3][section] = []
        elif line.startswith("- ") and section is not None:
            releases[-1][3][section].append(line[2:])
        elif line.startswith("  ") and section is not None and releases[-1][3][section]:
            releases[-1][3][section][-1] += " " + line.strip()
    return releases


def normal(text: str) -> str:
    return " ".join(text.split()).lower()


def duplicates(entries: list[str]) -> list[str]:
    """One message per bullet that repeats an earlier bullet or advisory."""
    problems = []
    seen_text: dict[str, int] = {}
    seen_advisory: dict[str, int] = {}
    for index, entry in enumerate(entries):
        key = normal(entry)
        if key in seen_text:
            problems.append(f"the same entry twice: {entry[:80]}")
        seen_text.setdefault(key, index)
        for advisory in {a.upper() for a in ADVISORY.findall(entry)}:
            if advisory in seen_advisory and seen_advisory[advisory] != index:
                problems.append(f"{advisory} is in two entries: {entry[:80]}")
            seen_advisory.setdefault(advisory, index)
    return problems


def pending(directory: Path):
    """Fragments as (name, type, text)."""
    found = []
    if not directory.is_dir():
        return found
    for path in sorted(directory.iterdir()):
        # `.gitignore`, `.gitkeep`, `.keep`, `readme`,
        # `readme.md` and `readme.rst` have no `directory`
        # part, in any letter case. `fullmatch` leaves them
        # unread.
        match = FRAGMENT.fullmatch(path.name)
        if match:
            found.append((path.name, match.group("type"), path.read_text(encoding="utf-8")))
    return found


def newest_release(releases):
    """The highest version in the changelog. That heading is the newest release."""
    return max(releases, key=lambda release: release[1])


def citation_errors(releases, citation: str) -> list[str]:
    """Fail when CITATION.cff does not name the newest changelog heading."""
    if not releases:
        return ["CITATION.cff has no CHANGELOG.md release heading to match"]
    name, _number, date, _sections = newest_release(releases)
    version = CITATION_VERSION.search(citation)
    released = CITATION_DATE.search(citation)
    errors = []
    if version is None:
        errors.append("CITATION.cff has no version")
    elif version.group(1) != name:
        errors.append(
            f"CITATION.cff version is {version.group(1)}; "
            f"the newest CHANGELOG.md heading is {name}"
        )
    if released is None:
        errors.append("CITATION.cff has no date-released")
    elif released.group(1) != date:
        errors.append(
            f"CITATION.cff date-released is {released.group(1)}; "
            f"the newest CHANGELOG.md heading {name} is dated {date}"
        )
    return errors


def check(version: str, changelog: str, fragments, citation: str | None = None) -> list[str]:
    errors = []
    releases = parse_changelog(changelog)
    for name, number, _date, sections in releases:
        if number > BASELINE and number[2] != 0:
            for kind in MINOR_ONLY:
                if kind in sections:
                    errors.append(
                        f"CHANGELOG.md {name} is a patch release with a {kind} section; "
                        "a feature or a removal needs a minor bump"
                    )
        every = [entry for entries in sections.values() for entry in entries]
        errors += [f"CHANGELOG.md {name}: {message}" for message in duplicates(every)]

    parts = version.split(".")
    patch = int(parts[2]) if len(parts) == 3 and parts[2].isdigit() else 0
    released = {name for name, _, _, _ in releases}
    if patch != 0 and version not in released:
        for name, kind, _ in fragments:
            if kind in FRAGMENT_MINOR_ONLY:
                errors.append(
                    f"changelog.d/{name} is a {kind} fragment and Cargo.toml says {version}, "
                    "a patch; a feature or a removal needs a minor bump"
                )
    errors += [f"changelog.d: {message}" for message in duplicates([text for _, _, text in fragments])]
    if citation is not None:
        errors += citation_errors(releases, citation)
    return errors


def workspace_version() -> str:
    with open(ROOT / "Cargo.toml", "rb") as f:
        return tomllib.load(f)["workspace"]["package"]["version"]


def selftest() -> int:
    top = "# Changelog\n\n<!-- towncrier release notes start -->\n\n"

    def release(name: str, body: str) -> str:
        return f"## {name} (2026-01-01)\n\n{body}\n"

    def cite(version: str, date: str) -> str:
        return f'version: "{version}"\ndate-released: {date}\n'

    feat = release("1.2.3", "### Features\n\n- A thing.\n\n### Fixes\n\n- A fix.\n")
    clean = release("1.2.3", "### Fixes\n\n- A fix.\n")
    cases = [
        ("patch with features", "1.2.3", top + feat, [], 1),
                ("minor with features", "1.3.0", top + release("1.3.0", "### Features\n\n- A.\n"), [], 0),
        ("patch with removals", "1.2.3", top + release("1.2.3", "### Removals\n\n- A.\n"), [], 1),
        ("patch with fixes", "1.2.3", top + release("1.2.3", "### Fixes\n\n- A.\n"), [], 0),
        ("patch fragment feature", "1.2.4", top + clean, [("+a.feature.md", "feature", "x")], 1),
        ("patch fragment bugfix", "1.2.4", top + clean, [("+a.bugfix.md", "bugfix", "x")], 0),
        ("minor fragment feature", "1.3.0", top + clean, [("+a.feature.md", "feature", "x")], 0),
        ("queued after patch release", "1.2.3", top + clean, [("+a.feature.md", "feature", "x")], 0),
        ("history before the baseline", "0.45.4", top + release("0.45.4", "### Features\n\n- A.\n")
         + release("0.41.3", "### Features\n\n- B.\n"), [], 0),
        ("same bullet twice", "1.3.0",
         top + release("1.3.0", "### Fixes\n\n- Same.\n\n### Miscellaneous\n\n- same.\n"), [], 1),
        ("advisory twice", "1.3.0",
         top + release("1.3.0", "### Fixes\n\n- Takes url 2.5.9 for RUSTSEC-2026-0592.\n\n"
                       "### Miscellaneous\n\n- The lock fixes RUSTSEC-2026-0592.\n"), [], 1),
        ("advisory twice in fragments", "1.3.0", top,
         [("+a.bugfix.md", "bugfix", "Fixes RUSTSEC-2026-0592."),
          ("+b.misc.md", "misc", "Also RUSTSEC-2026-0592.")], 1),
        ("two advisories", "1.3.0",
         top + release("1.3.0", "### Fixes\n\n- RUSTSEC-2026-0592.\n- RUSTSEC-2026-0593.\n"), [], 0),
        ("citation matches the newest heading", "1.3.0",
         top + release("1.3.0", "### Fixes\n\n- A.\n"), [], 0,
         cite("1.3.0", "2026-01-01")),
        ("citation date drifts", "0.46.0",
         top + "## 0.46.0 (2026-11-26)\n\n### Fixes\n\n- A.\n\n"
         "## 0.45.4 (2026-11-24)\n\n### Fixes\n\n- B.\n", [], 1,
         cite("0.46.0", "2026-11-24")),
        ("citation version drifts", "0.46.0",
         top + release("0.46.0", "### Fixes\n\n- A.\n"), [], 1,
         cite("0.45.4", "2026-01-01")),
        ("citation version and date drift", "0.46.0",
         top + release("0.46.0", "### Fixes\n\n- A.\n"), [], 2,
         cite("0.45.4", "2026-11-24")),
        ("citation fields missing", "0.46.0",
         top + release("0.46.0", "### Fixes\n\n- A.\n"), [], 2, "title: ljos\n"),
        ("citation follows the highest version", "0.46.0",
         top + "## 0.45.4 (2026-11-24)\n\n### Fixes\n\n- Old.\n\n"
         "## 0.46.0 (2026-11-26)\n\n### Fixes\n\n- New.\n", [], 1,
         cite("0.45.4", "2026-11-26")),
    ]
    bad = 0
    for case in cases:
        label, version, text, fragments, want = case[:5]
        citation = case[5] if len(case) > 5 else None
        got = len(check(version, text, fragments, citation))
        mark = "ok" if got == want else "WRONG"
        bad += mark == "WRONG"
        print(f"selftest {mark}: {label}: {got} problem(s)")

    with tempfile.TemporaryDirectory() as directory:
        fragment = Path(directory) / "123.feature.rst"
        fragment.write_text("A feature.\n", encoding="utf-8")
        found = pending(Path(directory))
        got = len(check("1.2.4", top + clean, found))
        mark = (
            "ok"
            if found == [("123.feature.rst", "feature", "A feature.\n")] and got == 1
            else "WRONG"
        )
        bad += mark == "WRONG"
        print(f"selftest {mark}: rst feature fragment: {got} problem(s)")

    fragment_cases = [
        ("feature fragment with no suffix", "123.feature", "feature", 1),
        ("empty issue feature name", ".feature", "feature", 1),
        ("empty issue feature fragment", ".feature.rst", "feature", 1),
        ("empty issue feature counter", ".feature.1.md", "feature", 1),
        ("empty issue removal fragment", ".removal.txt", "removal", 1),
        ("newline in the issue", "123\n.feature.rst", "feature", 1),
        ("rightmost type is bugfix", "123.feature.bugfix.md", "bugfix", 0),
        ("trailing newline reads feature", "123.feature.bugfix\n", "feature", 1),
        ("trailing newline reads misc", "123.misc.feature\n", "misc", 0),
    ]
    for label, name, kind, want in fragment_cases:
        with tempfile.TemporaryDirectory() as directory:
            text = "A fragment.\n"
            fragment = Path(directory) / name
            fragment.write_text(text, encoding="utf-8")
            found = pending(Path(directory))
            got = len(check("1.2.4", top + clean, found))
            mark = (
                "ok"
                if found == [(name, kind, text)] and got == want
                else "WRONG"
            )
            bad += mark == "WRONG"
            print(f"selftest {mark}: {label}: {got} problem(s)")

    with tempfile.TemporaryDirectory() as directory:
        name = "123.feature\n"
        fragment = Path(directory) / name
        fragment.write_text("A fragment.\n", encoding="utf-8")
        found = pending(Path(directory))
        got = len(check("1.2.4", top + clean, found))
        mark = "ok" if found == [] and got == 0 else "WRONG"
        bad += mark == "WRONG"
        print(f"selftest {mark}: trailing newline is unread: {got} problem(s)")

    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        for name in (
            ".gitignore",
            ".GITIGNORE",
            ".gitkeep",
            ".GitKeep",
            ".keep",
            ".KEEP",
            "readme",
            "README",
            "ReadMe",
            "readme.md",
            "README.md",
            "ReadMe.Md",
            "readme.rst",
            "README.rst",
            "ReadMe.Rst",
        ):
            (root / name).write_text("skip\n", encoding="utf-8")
        found = pending(root)
        mark = "ok" if found == [] else "WRONG"
        bad += mark == "WRONG"
        print(
            f"selftest {mark}: towncrier skip names stay unread: "
            f"{len(found)} fragment(s)"
        )
    return 1 if bad else 0


def main() -> int:
    if sys.argv[1:] == ["--selftest"]:
        return selftest()
    if sys.argv[1:]:
        print(__doc__)
        return 2
    version = workspace_version()
    errors = check(
        version,
        (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"),
        pending(ROOT / "changelog.d"),
        (ROOT / "CITATION.cff").read_text(encoding="utf-8"),
    )
    for error in errors:
        print(f"changelog-check: {error}", file=sys.stderr)
    if errors:
        return 1
    print(f"changelog-check: ok at {version}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
