#!/usr/bin/env python3
"""Fail when the changelog does not match the version bump it ships under.

CHANGELOG.md says a minor bump is a feature and a patch is a fix. Nothing
tied the two together: towncrier puts every `feature` fragment in a
"Features" section whatever version
`towncrier build --draft --version <version>` is given,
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
5. Two pending fragments do not share a key. The key is the issue, the
   category and the counter. An all-digit issue folds through `int`.
   An issue that starts with `+` is cleared and the counter comes from
   a per-category count that starts at 0. A digit `int` cannot read is
   an error that names the file.
6. When `ignore` is set, a name outside the skip set whose category is
   absent from the configured types is an error that names the file.
   `towncrier.toml` sets `ignore = []`, and `build.py` passes
   `strict=(config.ignore is not None)`. The skip set holds
   `.gitignore`, `.gitkeep`, `.keep`, `readme`, `readme.md`,
   `readme.rst` and each `ignore` entry, matched through `fnmatch` on
   the lower-cased name, for files and directories alike. Any other
   directory from `os.listdir` is an error that names it. A parsed
   directory is a read error, and the fragment key map records the
   neighboring files. A plain string `template` adds
   `os.path.basename` of that path to the skip set.

Releases up to and including BASELINE shipped before this check and are not
held to rule 1. Many of them, 0.45.4 among them, have a Features section
under a patch number, and they are tagged. BASELINE does not move.

    python3 scripts/changelog-check.py
    python3 scripts/changelog-check.py --selftest

The draft command in this repo is `towncrier build --draft --version <version>`.
Run it from the checkout root.
"""

from __future__ import annotations

import os
import re
import sys
import tempfile
import tomllib
from fnmatch import fnmatch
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
# `load.py` uses `[-\w.]+:[-\w.]+` for a `package:resource` template.
RESOURCE_TEMPLATE = re.compile(r"[-\w.]+:[-\w.]+$")


def plain_template_basename(template: object) -> str | None:
    """`os.path.basename` when `config.template` stays a `str`.

    `load.py` turns a `package:resource` value into a tuple and leaves
    any other string as a path. `find_fragments` adds
    `os.path.basename` of that path to the skip set.
    """
    if not isinstance(template, str):
        return None
    if RESOURCE_TEMPLATE.match(template):
        return None
    return os.path.basename(template)


def load_fragment_config(
    path: Path | None = None,
) -> tuple[tuple[str, ...], str, set[str], bool]:
    """Types, orphan prefix, skip set and strict flag from `towncrier.toml`.

    `path` selects another file for `--selftest`. The default is the
    checkout `towncrier.toml`.
    """
    source = ROOT / "towncrier.toml" if path is None else path
    with open(source, "rb") as handle:
        loaded = tomllib.load(handle)
    tool = loaded["tool"]["towncrier"]
    names = tuple(entry["directory"] for entry in tool["type"])
    prefix = tool.get("orphan_prefix", "+")
    skip = {
        ".gitignore",
        ".gitkeep",
        ".keep",
        "readme",
        "readme.md",
        "readme.rst",
    }
    # A plain string `template` is a path. `find_fragments` adds
    # `os.path.basename` of that path as written, and `fnmatch` compares
    # the lower-cased filename with that pattern.
    basename = plain_template_basename(tool.get("template"))
    if basename is not None:
        skip.add(basename)
    # `build.py` sets `strict=(config.ignore is not None)`. An empty
    # `ignore` list leaves the skip set unchanged and turns strict on.
    ignore = tool["ignore"] if "ignore" in tool else None
    if ignore:
        skip.update(name.lower() for name in ignore)
    return names, prefix, skip, ignore is not None


# `ignore = []` is a list, so strict mode is on for this checkout.
TYPE_NAMES, ORPHAN_PREFIX, SKIP_NAMES, STRICT = load_fragment_config()


def skipped(name: str) -> bool:
    """`.gitignore`, `.gitkeep`, `.keep`, `readme`, `readme.md` and `readme.rst`.

    Towncrier matches these six in any letter case before it parses a name.
    A plain string `template` adds its basename as written, and `fnmatch`
    compares that entry with the lower-cased name.
    """
    lowered = name.lower()
    return any(fnmatch(lowered, pattern) for pattern in SKIP_NAMES)


# The category is the rightmost `.`-separated part that equals a
# `directory` value in `towncrier.toml` and has a part before it.
# The issue is the parts before that category, with surrounding
# whitespace removed. An all-digit issue becomes `str(int(issue))`.
# The counter starts at 0. It becomes `int(part)` when the next part
# has `str.isdigit` true. A trailing newline stays on the last part,
# so `123.feature.bugfix\n` is a `feature` fragment. `123.feature\n`
# has no category. An empty issue matches. A newline inside the issue
# matches. `.feature.rst` and `123.feature` are `feature` fragments.
# `123.feature.bugfix.md` is a `bugfix` fragment. A digit `int` cannot
# read, such as `²`, raises `ValueError`.
def parse_fragment_basename(basename: str) -> tuple[str, str, int] | None:
    parts = basename.split(".")
    if len(parts) == 1:
        return None
    for index in range(len(parts) - 1, 0, -1):
        if parts[index] not in TYPE_NAMES:
            continue
        issue = ".".join(parts[:index]).strip()
        if issue.isdigit():
            issue = str(int(issue))
        counter = 0
        if len(parts) > index + 1 and parts[index + 1].isdigit():
            counter = int(parts[index + 1])
        return issue, parts[index], counter
    return None


def classify_basename(
    name: str,
) -> tuple[tuple[str, str, int] | None, str | None]:
    """Return `(record, error)` for one basename.

    A digit `int` cannot read, or a strict-mode name whose category is
    absent, sets `error`. A parsed name returns the record.
    """
    try:
        record = parse_fragment_basename(name)
    except ValueError:
        return None, (
            f"changelog.d/{name}: a digit in this fragment name cannot be read"
        )
    if record is None and STRICT:
        return None, f"changelog.d/{name}: invalid news fragment name"
    return record, None


def fragment_index(
    names: list[str],
) -> tuple[dict[str, tuple[str, str, int]], list[str]]:
    """Map each parsed name to `(issue, category, counter)`.

    Walk `names` in order. An issue that starts with the orphan
    prefix is cleared, and the counter comes from a per-category
    count that starts at 0. The first name keeps a repeated key.
    A later name adds an error. A digit `int` cannot read adds an
    error that names the file. In strict mode, a name outside the
    skip set whose category is absent adds an error that names the
    file.
    """
    keys: dict[str, tuple[str, str, int]] = {}
    errors: list[str] = []
    seen: dict[tuple[str, str, int], str] = {}
    orphans: dict[str, int] = {}
    for name in names:
        if skipped(name):
            continue
        record, error = classify_basename(name)
        if error is not None:
            errors.append(error)
            continue
        if record is None:
            continue
        issue, category, counter = record
        if ORPHAN_PREFIX and issue.startswith(ORPHAN_PREFIX):
            issue = ""
            counter = orphans.get(category, 0)
            orphans[category] = counter + 1
        key = (issue, category, counter)
        prior = seen.get(key)
        if prior is not None:
            errors.append(
                f"changelog.d/{name} and changelog.d/{prior} share one fragment key"
            )
            continue
        seen[key] = name
        keys[name] = key
    return keys, errors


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


def collect(directory: Path):
    """Fragments as `(name, type, text)`, plus key, digit and name errors.

    The walk order is `os.listdir`, the order `find_fragments` uses.
    Fragment text uses `encoding="utf-8"` and `errors="replace"`.
    `find_fragments` raises `IsADirectoryError` when `Path.read_text`
    reads a parsed directory. Here `is_dir()` finds that directory, it
    adds a read error, and the fragment key map records the
    neighboring files. A directory with a skipped name, such as
    `.gitkeep` or `readme`, stays skipped as `find_fragments` skips it.
    """
    if not directory.is_dir():
        return [], []
    names = list(os.listdir(directory))
    errors: list[str] = []
    indexed: list[str] = []
    for name in names:
        path = directory / name
        if not path.is_dir():
            indexed.append(name)
            continue
        if skipped(name):
            continue
        record, error = classify_basename(name)
        if error is not None:
            errors.append(error)
            continue
        if record is None:
            continue
        errors.append(f"changelog.d/{name}: reading this directory fails")
    keys, key_errors = fragment_index(indexed)
    errors.extend(key_errors)
    fragments = []
    for name in indexed:
        key = keys.get(name)
        if key is None:
            continue
        text = (directory / name).read_text(encoding="utf-8", errors="replace")
        fragments.append((name, key[1], text))
    return fragments, errors


def pending(directory: Path):
    """Fragments as (name, type, text)."""
    fragments, _errors = collect(directory)
    return fragments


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

    reported_names = (
        ("trailing newline is reported", "123.feature\n"),
        ("notes.txt is reported", "notes.txt"),
        ("swapped type is reported", "feature.124"),
        ("template name is reported", "default.md"),
    )
    for label, name in reported_names:
        with tempfile.TemporaryDirectory() as directory:
            fragment = Path(directory) / name
            fragment.write_text("A fragment.\n", encoding="utf-8")
            found, name_errors = collect(Path(directory))
            text = "\n".join(name_errors)
            got = len(name_errors)
            mark = (
                "ok"
                if found == []
                and got == 1
                and name in text
                and "invalid news fragment name" in text
                else "WRONG"
            )
            bad += mark == "WRONG"
            print(f"selftest {mark}: {label}: {got} problem(s)")

    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "7.feature.md").mkdir()
        found, name_errors = collect(root)
        text = "\n".join(name_errors)
        got = len(name_errors)
        mark = (
            "ok"
            if found == []
            and got == 1
            and "7.feature.md" in text
            and "reading this directory fails" in text
            else "WRONG"
        )
        bad += mark == "WRONG"
        print(f"selftest {mark}: directory is reported: {got} problem(s)")

    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / ".gitkeep").write_text("", encoding="utf-8")
        (root / "README.md").write_text("Notes.\n", encoding="utf-8")
        found, name_errors = collect(root)
        got = len(found) + len(name_errors)
        mark = "ok" if got == 0 else "WRONG"
        bad += mark == "WRONG"
        print(
            f"selftest {mark}: .gitkeep and README.md stay skipped: "
            f"{got} problem(s)"
        )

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
        found, name_errors = collect(root)
        got = len(found) + len(name_errors)
        mark = "ok" if got == 0 else "WRONG"
        bad += mark == "WRONG"
        print(
            f"selftest {mark}: towncrier skip names stay unread: "
            f"{got} fragment(s)"
        )

    def files_case(label: str, names: tuple[str, ...], want: int, kind: str) -> None:
        nonlocal bad
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in names:
                (root / name).write_text(f"Body for {name}.\n", encoding="utf-8")
            found, name_errors = collect(root)
            got = len(check("1.3.0", top + clean, found)) + len(name_errors)
            text = "\n".join(name_errors)
            if kind == "digit":
                kind_ok = (
                    len(name_errors) == want
                    and "cannot be read" in text
                    and all(name in text for name in names)
                )
            elif kind == "key":
                kind_ok = (
                    len(name_errors) == want
                    and "share one fragment key" in text
                    and all(name in text for name in names)
                )
            else:
                kind_ok = name_errors == []
            mark = "ok" if got == want and kind_ok else "WRONG"
            bad += mark == "WRONG"
            print(f"selftest {mark}: {label}: {got} problem(s)")

    file_cases = [
        ("leading zeros clash", ("007.feature.md", "7.feature.md"), 1, "key"),
        (
            "leading zeros with another counter",
            ("007.feature.md", "7.feature.1.md"),
            0,
            "ok",
        ),
        (
            "orphan fragments stay distinct",
            ("+a.feature.md", "+a.feature.0.md"),
            0,
            "ok",
        ),
        (
            "orphan key clashes with an empty issue",
            (".feature.md", "+a.feature.md"),
            1,
            "key",
        ),
        (
            "missing counter clashes with counter zero",
            ("123.feature.md", "123.feature.0.md"),
            1,
            "key",
        ),
        (
            "counter one stays distinct",
            ("123.feature.md", "123.feature.1.md"),
            0,
            "ok",
        ),
        ("fullwidth digits clash", ("７.feature.md", "7.feature.md"), 1, "key"),
        (
            "fullwidth digits stay distinct",
            ("７.feature.md", "8.feature.md"),
            0,
            "ok",
        ),
        ("superscript counter", ("123.feature.².md",), 1, "digit"),
        ("superscript issue", ("².feature.md",), 1, "digit"),
        ("circled digit issue", ("①.feature.md",), 1, "digit"),
        (
            "stripped newline shares the issue",
            ("123\n.feature.md", "123.feature.md"),
            1,
            "key",
        ),
    ]
    for label, names, want, kind in file_cases:
        files_case(label, names, want, kind)

    indexed = [
        (
            "folded leading zeros",
            ["007.feature.md", "7.feature.1.md"],
            {
                "007.feature.md": ("7", "feature", 0),
                "7.feature.1.md": ("7", "feature", 1),
            },
            0,
        ),
        (
            "orphan counters in list order",
            ["+a.feature.md", "+a.feature.0.md"],
            {
                "+a.feature.md": ("", "feature", 0),
                "+a.feature.0.md": ("", "feature", 1),
            },
            0,
        ),
        (
            "orphan then empty issue",
            ["+a.feature.md", ".feature.md"],
            {"+a.feature.md": ("", "feature", 0)},
            1,
        ),
        (
            "empty issue then orphan",
            [".feature.md", "+a.feature.md"],
            {".feature.md": ("", "feature", 0)},
            1,
        ),
        (
            "fullwidth decimal issue",
            ["７.bugfix.md"],
            {"７.bugfix.md": ("7", "bugfix", 0)},
            0,
        ),
        (
            "fullwidth decimal counter",
            ["7.feature.１.md", "7.feature.1.md"],
            {"7.feature.１.md": ("7", "feature", 1)},
            1,
        ),
    ]
    for label, names, want_keys, want_errors in indexed:
        keys, errors = fragment_index(names)
        mark = "ok" if keys == want_keys and len(errors) == want_errors else "WRONG"
        bad += mark == "WRONG"
        print(f"selftest {mark}: {label}: {len(errors)} problem(s)")

    # `Path.read_text` in `find_fragments` uses `errors="replace"`.
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "9.bugfix.md").write_bytes(b"caf\xe9\n")
        try:
            found, name_errors = collect(root)
        except UnicodeDecodeError:
            found, name_errors = [], ["UnicodeDecodeError"]
        mark = (
            "ok"
            if found == [("9.bugfix.md", "bugfix", "caf\ufffd\n")]
            and name_errors == []
            else "WRONG"
        )
        bad += mark == "WRONG"
        print(
            f"selftest {mark}: non-utf-8 fragment bytes are replaced: "
            f"{len(name_errors)} problem(s)"
        )

    # A `str` `config.template` adds `os.path.basename` to the skip set.
    # A `package:resource` value stays a tuple.
    def load_case(toml_text: str, files: dict[str, str]):
        global TYPE_NAMES, ORPHAN_PREFIX, SKIP_NAMES, STRICT
        saved = (TYPE_NAMES, ORPHAN_PREFIX, SKIP_NAMES, STRICT)
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fragments = root / "changelog.d"
            fragments.mkdir()
            (root / "towncrier.toml").write_text(toml_text, encoding="utf-8")
            for name, text in files.items():
                (fragments / name).write_text(text, encoding="utf-8")
            TYPE_NAMES, ORPHAN_PREFIX, SKIP_NAMES, STRICT = load_fragment_config(
                root / "towncrier.toml"
            )
            try:
                return collect(fragments)
            finally:
                TYPE_NAMES, ORPHAN_PREFIX, SKIP_NAMES, STRICT = saved

    types = """
[[tool.towncrier.type]]
directory = "feature"
name = "Features"
showcontent = true

[[tool.towncrier.type]]
directory = "bugfix"
name = "Fixes"
showcontent = true

[[tool.towncrier.type]]
directory = "doc"
name = "Documentation"
showcontent = true

[[tool.towncrier.type]]
directory = "removal"
name = "Removals"
showcontent = true

[[tool.towncrier.type]]
directory = "misc"
name = "Miscellaneous"
showcontent = true
"""
    header = (
        '[tool.towncrier]\nname = "ljos"\ndirectory = "changelog.d"\n'
        'filename = "CHANGELOG.md"\nignore = []\n'
    )
    found, name_errors = load_case(
        header + 'template = "snippets/custom.md"\n' + types,
        {"custom.md": "Template body.\n", "4.bugfix.md": "A fix.\n"},
    )
    found_resource, resource_errors = load_case(
        header + 'template = "towncrier:default"\n' + types,
        {"default.md": "Builtin name.\n", "4.bugfix.md": "A fix.\n"},
    )
    resource_text = "\n".join(resource_errors)
    mark = (
        "ok"
        if plain_template_basename("snippets/custom.md") == "custom.md"
        and plain_template_basename("towncrier:default") is None
        and plain_template_basename("towncrier.templates:default.md") is None
        and plain_template_basename(None) is None
        and found == [("4.bugfix.md", "bugfix", "A fix.\n")]
        and name_errors == []
        and ("4.bugfix.md", "bugfix", "A fix.\n") in found_resource
        and len(resource_errors) == 1
        and "default.md" in resource_text
        and "invalid news fragment name" in resource_text
        else "WRONG"
    )
    bad += mark == "WRONG"
    print(
        f"selftest {mark}: string template basename is skipped: "
        f"{len(name_errors)} path problem(s)"
    )

    # `find_fragments` adds the basename as written, so `Custom.md`
    # never matches a lower-cased name. `load.py` anchors the resource
    # pattern at both ends, so a `/` before or after the colon keeps the
    # value a path.
    found_case, case_errors = load_case(
        header + 'template = "snippets/Custom.md"\n' + types,
        {"custom.md": "Template body.\n", "4.bugfix.md": "A fix.\n"},
    )
    mark = (
        "ok"
        if plain_template_basename("pkg:dir/file.md") == "file.md"
        and plain_template_basename("a/b:c.md") == "b:c.md"
        and found_case == [("4.bugfix.md", "bugfix", "A fix.\n")]
        and case_errors == ["changelog.d/custom.md: invalid news fragment name"]
        else "WRONG"
    )
    bad += mark == "WRONG"
    print(
        f"selftest {mark}: template basename keeps its case and colon paths: "
        f"{len(case_errors)} problem(s)"
    )

    # `find_fragments` skips a directory whose name is in the skip set.
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / ".gitkeep").mkdir()
        (root / "readme").mkdir()
        (root / "README.md").mkdir()
        found, name_errors = collect(root)
        got = len(found) + len(name_errors)
        mark = "ok" if got == 0 else "WRONG"
        bad += mark == "WRONG"
        print(
            f"selftest {mark}: skip-set directory stays skipped: "
            f"{got} problem(s)"
        )

    # In strict mode `find_fragments` fails a directory whose name does
    # not parse, and `int` fails on a digit it cannot read, before any
    # read.
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "notes").mkdir()
        (root / "².feature.md").mkdir()
        found, name_errors = collect(root)
        mark = (
            "ok"
            if found == []
            and sorted(name_errors)
            == [
                "changelog.d/notes: invalid news fragment name",
                "changelog.d/².feature.md: a digit in this fragment name cannot be read",
            ]
            else "WRONG"
        )
        bad += mark == "WRONG"
        print(
            f"selftest {mark}: unparsed directory names are reported: "
            f"{len(name_errors)} problem(s)"
        )

    # `find_fragments` raises `IsADirectoryError` when `Path.read_text`
    # reads a parsed directory. `collect` reports it through `is_dir()`,
    # and the fragment key map records the neighboring file.
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "7.feature.md").mkdir()
        (root / "7.feature.rst").write_text("A feature.\n", encoding="utf-8")
        found, name_errors = collect(root)
        mark = (
            "ok"
            if found == [("7.feature.rst", "feature", "A feature.\n")]
            and name_errors
            == ["changelog.d/7.feature.md: reading this directory fails"]
            else "WRONG"
        )
        bad += mark == "WRONG"
        print(
            f"selftest {mark}: directory read error keeps the neighboring file: "
            f"{len(name_errors)} problem(s)"
        )
    return 1 if bad else 0


def main() -> int:
    if sys.argv[1:] == ["--selftest"]:
        return selftest()
    if sys.argv[1:]:
        print(__doc__)
        return 2
    version = workspace_version()
    fragments, name_errors = collect(ROOT / "changelog.d")
    errors = name_errors + check(
        version,
        (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"),
        fragments,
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
