#!/usr/bin/env python3

import re
import unittest

from gen_samples import (
    ROOT,
    ljos_version,
    listening_port,
    replace_region,
    unwrap_breaks,
    version_regions,
)

DOCS_PAGES = ("docs/orgmode/*.org", "docs/source/*.rst")
_BEGIN = re.compile(r"^(#|\.\.) BEGIN ljos-sample (doctor|help)$", re.MULTILINE)


def marker_pairs(text: str) -> list[tuple[str, str]]:
    """The doctor and help marker pairs of a page: a BEGIN line and the END line after it."""
    found = []
    for match in _BEGIN.finditer(text):
        lead, key = match.groups()
        end = f"{lead} END ljos-sample {key}"
        if re.compile(f"^{re.escape(end)}$", re.MULTILINE).search(text, match.end()):
            found.append((match.group(0), end))
    return found


def doc_version_blocks() -> list[tuple[str, str, str]]:
    """The doctor and help blocks the docs pages hold, found by their marker lines."""
    found = []
    for pattern in DOCS_PAGES:
        for page in sorted(ROOT.glob(pattern)):
            text = page.read_text(encoding="utf-8")
            for begin, end in marker_pairs(text):
                found.append((str(page.relative_to(ROOT)), begin, end))
    return sorted(found)


class UnwrapBreaksTests(unittest.TestCase):
    def test_a_wrap_break_and_its_indent_become_one_space(self) -> None:
        self.assertEqual(
            unwrap_breaks("ljos-consensus is not on PATH. Install it\n  with `cargo install`."),
            "ljos-consensus is not on PATH. Install it with `cargo install`.",
        )
        self.assertEqual(unwrap_breaks("from seat-one\nto seat-two"), "from seat-one to seat-two")

    def test_a_tab_turned_into_spaces_is_caught(self) -> None:
        needle = "source\tLJOS_SEAT"
        self.assertIn(needle, unwrap_breaks("seat\tada\nsource\tLJOS_SEAT\n"))
        self.assertNotIn(needle, unwrap_breaks("seat    ada\nsource  LJOS_SEAT\n"))
        self.assertNotIn(needle, unwrap_breaks("source LJOS_SEAT\n"))

    def test_spaces_inside_a_line_stay(self) -> None:
        self.assertNotEqual(unwrap_breaks("a  b"), "a b")
        self.assertNotEqual(unwrap_breaks("a\t\nb"), "a b")


class ListeningPortTests(unittest.TestCase):
    def test_a_line_cut_before_or_inside_the_port_is_not_read_yet(self) -> None:
        for partial in (
            "writer: listening on http://",
            "writer: listening on http://127.0.0.1",
            "writer: listening on http://127.0.0.1:",
            "writer: listening on http://127.0.0.1:87",
        ):
            self.assertIsNone(listening_port(partial), partial)

    def test_a_whole_host_and_port_is_read(self) -> None:
        self.assertEqual(listening_port("writer: listening on http://127.0.0.1:8765\n"), 8765)
        self.assertEqual(listening_port("listening on http://localhost:41234/ (ctrl-c)"), 41234)


class MarkerPairTests(unittest.TestCase):
    ORG = ("# BEGIN ljos-sample doctor", "# END ljos-sample doctor")
    RST = (".. BEGIN ljos-sample help", ".. END ljos-sample help")

    def test_an_end_after_its_begin_makes_a_pair(self) -> None:
        text = f"{self.ORG[0]}\nbody\n{self.ORG[1]}\n{self.RST[0]}\nbody\n{self.RST[1]}\n"
        self.assertEqual(marker_pairs(text), [self.ORG, self.RST])

    def test_an_end_before_its_begin_makes_no_pair(self) -> None:
        text = f"{self.ORG[1]}\nbody\n{self.ORG[0]}\nbody\n"
        self.assertEqual(marker_pairs(text), [])

    def test_a_begin_with_no_end_makes_no_pair(self) -> None:
        self.assertEqual(marker_pairs(f"{self.RST[0]}\nbody\n"), [])


class ReplaceRegionTests(unittest.TestCase):
    BEGIN = "# BEGIN ljos-sample doctor"
    END = "# END ljos-sample doctor"

    def test_a_stray_end_above_a_good_block_is_accepted(self) -> None:
        text = f"{self.END}\nintro\n{self.BEGIN}\nold\n{self.END}\ntail\n"
        want = f"{self.END}\nintro\n{self.BEGIN}\nnew\n{self.END}\ntail\n"
        self.assertEqual(replace_region(text, self.BEGIN, self.END, "new\n"), want)

    def test_an_end_only_before_its_begin_is_missing(self) -> None:
        text = f"{self.END}\nbody\n{self.BEGIN}\nold\n"
        with self.assertRaises(SystemExit):
            replace_region(text, self.BEGIN, self.END, "new\n")

    def test_a_begin_with_no_end_is_missing(self) -> None:
        with self.assertRaises(SystemExit):
            replace_region(f"{self.BEGIN}\nold\n", self.BEGIN, self.END, "new\n")

    def test_an_end_with_no_begin_is_missing(self) -> None:
        text = f"#+title: Check\n\nProse above the sample.\n{self.END}\ntail\n"
        with self.assertRaises(SystemExit):
            replace_region(text, self.BEGIN, self.END, "new\n")


class VersionRegionsTests(unittest.TestCase):
    def test_the_docs_hold_four_version_blocks(self) -> None:
        self.assertEqual(len(doc_version_blocks()), 4)

    def test_the_generator_writes_the_blocks_the_docs_hold(self) -> None:
        regions = version_regions("DOCTOR\n", "HELP\n")
        found = [(str(path.relative_to(ROOT)), begin, end) for path, begin, end, _ in regions]
        self.assertEqual(sorted(found), doc_version_blocks())

    def test_the_bump_rewrites_the_blocks_the_docs_hold(self) -> None:
        self.assertEqual(sorted(ljos_version.SAMPLE_REGIONS), doc_version_blocks())

    def test_each_block_gets_its_own_sample(self) -> None:
        for path, begin, _, body in version_regions("DOCTOR\n", "HELP\n"):
            want = "DOCTOR" if begin.endswith("doctor") else "HELP"
            self.assertIn(want, body, str(path))


if __name__ == "__main__":
    unittest.main()
