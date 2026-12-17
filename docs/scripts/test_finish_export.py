#!/usr/bin/env python3

import contextlib
import io
import pathlib
import sys
import tempfile
import types
import unittest
from unittest import mock

from finish_export import _crate_version, _sentences, mismatched_ljos_versions

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

import ljos_version  # noqa: E402

DOCTOR_ROW = "ok\tljos\t/path/to/ljos  {have}  crates.io (cached) {cached}\n"


class FinishExportTests(unittest.TestCase):
    def test_the_version_sentence_survives_the_description_cap(self) -> None:
        prose = (
            "A plan is how a seat opens a day's work: one parent, an ordered checklist, "
            "and the next unfinished item. "
            "This page installs ljos, stores a lesson, opens that plan, "
            "and puts a second seat on a ticket. "
            "It describes ljos 0.46.0."
        )
        self.assertGreater(len(prose), 220)
        self.assertIn("ljos 0.46.0", _sentences(prose))

    def test_a_different_ljos_version_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/source"
            page.mkdir(parents=True)
            (page / "note.rst").write_text("It describes ljos 9.9.9.\n", encoding="utf-8")
            bad = mismatched_ljos_versions(root)
            self.assertEqual(len(bad), 1)
            self.assertIn("ljos 9.9.9", bad[0])
            self.assertIn(_crate_version(), bad[0])

    def test_the_crate_version_is_accepted(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/orgmode"
            page.mkdir(parents=True)
            text = f"It describes ljos {_crate_version()}.\n"
            (page / "note.org").write_text(text, encoding="utf-8")
            self.assertEqual(mismatched_ljos_versions(root), [])

    def test_a_stale_cached_column_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/orgmode"
            page.mkdir(parents=True)
            row = DOCTOR_ROW.format(have=_crate_version(), cached="9.9.9")
            (page / "note.org").write_text(row, encoding="utf-8")
            bad = mismatched_ljos_versions(root)
            self.assertEqual(len(bad), 1)
            self.assertIn("(cached) 9.9.9", bad[0])
            self.assertIn(_crate_version(), bad[0])

    def test_the_crate_version_in_the_cached_column_is_accepted(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/source"
            page.mkdir(parents=True)
            row = DOCTOR_ROW.format(have=_crate_version(), cached=_crate_version())
            (page / "note.rst").write_text(row, encoding="utf-8")
            self.assertEqual(mismatched_ljos_versions(root), [])


    def test_a_v_prefixed_version_is_read(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/orgmode"
            page.mkdir(parents=True)
            text = "ljos v9.9.9\ncrates.io (cached) v9.9.9\n"
            (page / "note.org").write_text(text, encoding="utf-8")
            bad = mismatched_ljos_versions(root)
            self.assertEqual(len(bad), 2)
            self.assertIn("ljos 9.9.9", bad[0])
            self.assertIn("(cached) 9.9.9", bad[1])
            text = f"ljos v{_crate_version()}\ncrates.io (cached) v{_crate_version()}\n"
            (page / "note.org").write_text(text, encoding="utf-8")
            self.assertEqual(mismatched_ljos_versions(root), [])

    def test_a_tab_before_the_version_is_read(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/orgmode"
            page.mkdir(parents=True)
            (page / "note.org").write_text(
                "ljos\t9.9.9\ncrates.io (cached)\t9.9.9\n", encoding="utf-8"
            )
            bad = mismatched_ljos_versions(root)
            self.assertEqual(len(bad), 2)
            self.assertIn("ljos 9.9.9", bad[0])
            self.assertIn("(cached) 9.9.9", bad[1])

    def test_a_cached_in_prose_is_not_read_as_the_column(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/source"
            page.mkdir(parents=True)
            (page / "note.rst").write_text(
                "The (cached) 9.9.9 copy is a different thing.\n", encoding="utf-8"
            )
            self.assertEqual(mismatched_ljos_versions(root), [])


class SampleVersionTests(unittest.TestCase):
    BEGIN = "# BEGIN ljos-sample doctor"
    END = "# END ljos-sample doctor"

    def page(self, have: str, cached: str) -> str:
        return (
            "ljos 0.1.0 outside the block\n"
            f"{self.BEGIN}\n"
            "$ ljos --version\n"
            f"ljos {have}\n"
            + DOCTOR_ROW.format(have=have, cached=cached)
            + f"{self.END}\n"
            "(cached) 0.1.0 outside the block\n"
        )

    def test_a_bump_sets_both_versions_of_a_sample(self) -> None:
        stale = self.page("0.1.0", "0.1.0")
        fixed = ljos_version.sample_versions(stale, self.BEGIN, self.END, "9.9.9")
        self.assertEqual(fixed, self.page("9.9.9", "9.9.9"))

    def test_a_bump_leaves_a_current_sample_as_it_is(self) -> None:
        current = self.page("9.9.9", "9.9.9")
        bumped = ljos_version.sample_versions(current, self.BEGIN, self.END, "9.9.9")
        self.assertEqual(bumped, current)

    def test_a_bumped_page_passes_the_version_check(self) -> None:
        want = _crate_version()
        stale = self.page("0.1.0", "0.1.0").replace("0.1.0 outside", f"{want} outside")
        fixed = ljos_version.sample_versions(stale, self.BEGIN, self.END, want)
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/orgmode"
            page.mkdir(parents=True)
            (page / "note.org").write_text(stale, encoding="utf-8")
            self.assertEqual(len(mismatched_ljos_versions(root)), 3)
            (page / "note.org").write_text(fixed, encoding="utf-8")
            self.assertEqual(mismatched_ljos_versions(root), [])

    def test_a_bump_keeps_a_v_prefix(self) -> None:
        stale = (
            f"{self.BEGIN}\nljos v0.1.0\n"
            "ok  ljos  /p/ljos  v0.1.0  crates.io (cached) v0.1.0\n"
            f"{self.END}\n"
        )
        fixed = ljos_version.sample_versions(stale, self.BEGIN, self.END, "9.9.9")
        self.assertEqual(fixed, stale.replace("0.1.0", "9.9.9"))

    def test_a_bumped_v_prefixed_page_passes_the_version_check(self) -> None:
        want = _crate_version()
        stale = f"{self.BEGIN}\nljos v0.1.0\ncrates.io (cached) v0.1.0\n{self.END}\n"
        fixed = ljos_version.sample_versions(stale, self.BEGIN, self.END, want)
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            page = root / "docs/orgmode"
            page.mkdir(parents=True)
            (page / "note.org").write_text(stale, encoding="utf-8")
            self.assertEqual(len(mismatched_ljos_versions(root)), 2)
            (page / "note.org").write_text(fixed, encoding="utf-8")
            self.assertEqual(mismatched_ljos_versions(root), [])

    def test_a_bump_sets_a_version_after_a_tab(self) -> None:
        stale = f"{self.BEGIN}\nljos\t0.1.0\ncrates.io (cached)\t0.1.0\n{self.END}\n"
        fixed = ljos_version.sample_versions(stale, self.BEGIN, self.END, "9.9.9")
        self.assertEqual(
            fixed,
            f"{self.BEGIN}\nljos\t9.9.9\ncrates.io (cached)\t9.9.9\n{self.END}\n",
        )

    def test_a_bump_leaves_a_cached_in_prose_as_it_is(self) -> None:
        text = f"{self.BEGIN}\nThe (cached) 0.1.0 copy.\n{self.END}\n"
        self.assertEqual(ljos_version.sample_versions(text, self.BEGIN, self.END, "9.9.9"), text)

    def test_a_missing_block_stops_the_bump(self) -> None:
        with self.assertRaises(SystemExit):
            ljos_version.sample_versions("ljos 0.1.0\n", self.BEGIN, self.END, "9.9.9")

    def test_the_checked_in_samples_are_where_the_bump_looks(self) -> None:
        want = ljos_version.version()
        for name, begin, end in ljos_version.SAMPLE_REGIONS:
            text = (ROOT / name).read_text(encoding="utf-8")
            self.assertEqual(ljos_version.sample_versions(text, begin, end, want), text, name)

    def test_the_bump_command_rewrites_the_samples(self) -> None:
        class FakeCog:
            def main(self, argv: list[str]) -> int:
                return 0

        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / "Cargo.toml").write_text(
                '[workspace.package]\nversion = "9.9.9"\n', encoding="utf-8"
            )
            for name, begin, end in ljos_version.SAMPLE_REGIONS:
                page = root / name
                page.parent.mkdir(parents=True, exist_ok=True)
                body = "ljos 0.1.0\n" + DOCTOR_ROW.format(have="0.1.0", cached="0.1.0")
                page.write_text(f"{begin}\n{body}{end}\n", encoding="utf-8")
            with (
                mock.patch.object(ljos_version, "ROOT", root),
                mock.patch.object(ljos_version, "COGFILES", root / "cogfiles.txt"),
                mock.patch.object(ljos_version, "write_json"),
                mock.patch.dict(sys.modules, {"cogapp": types.SimpleNamespace(Cog=FakeCog)}),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                self.assertEqual(ljos_version.main(), 0)
            for name, _, _ in ljos_version.SAMPLE_REGIONS:
                text = (root / name).read_text(encoding="utf-8")
                self.assertIn("ljos 9.9.9\n", text, name)
                self.assertIn("(cached) 9.9.9\n", text, name)
                self.assertNotIn("0.1.0", text, name)


if __name__ == "__main__":
    unittest.main()
