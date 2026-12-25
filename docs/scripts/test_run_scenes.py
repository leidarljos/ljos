#!/usr/bin/env python3

import tempfile
import unittest
from pathlib import Path

from run_scenes import Names, Shell, run_page
from scenes import Page, Scene


class NamesTests(unittest.TestCase):
    def test_tickets_are_numbered_in_the_order_they_appear(self) -> None:
        names = Names()
        self.assertEqual(names.shown("demo-x1y2 waits on demo-a9b8"), "demo-1 waits on demo-2")
        self.assertEqual(names.shown("demo-a9b8 is done"), "demo-2 is done")
        self.assertEqual(names.real("ljos show demo-2"), "ljos show demo-a9b8")

    def test_the_short_and_the_long_form_of_a_memory_share_a_name(self) -> None:
        names = Names()
        long = "0f1e2d3c" + "4" * 24
        self.assertEqual(names.shown("  id 0f1e2d3c, next review"), "  id a6ae2751, next review")
        self.assertEqual(names.shown(f"{long}\tlesson"), "a6ae2751…\tlesson")
        self.assertEqual(names.real("ljos forget a6ae2751"), "ljos forget 0f1e2d3c")

    def test_two_signing_keys_get_two_names(self) -> None:
        names = Names()
        first = names.shown("signed by reviewer with key 0123456789ab… session ada")
        second = names.shown("signed by reader with key ba9876543210… session ada")
        self.assertEqual(first, "signed by reviewer with key 1ddea88a415e… session ada")
        self.assertEqual(second, "signed by reader with key 666df4ff7ce8… session ada")

    def test_a_checksum_is_not_a_memory(self) -> None:
        digest = "409efc70" * 8
        self.assertEqual(Names().shown(f"sha {digest}"), f"sha {digest}")

    def test_a_name_nothing_printed_stops_the_run(self) -> None:
        with self.assertRaisesRegex(SystemExit, "nothing has printed demo-3"):
            Names().real("ljos show demo-3")


class ShellTests(unittest.TestCase):
    def run_lines(self, *lines: str) -> list[tuple[int, str]]:
        with tempfile.TemporaryDirectory() as home:
            env = {"HOME": home, "PATH": "/usr/bin:/bin", "TERM": "dumb"}
            with Shell(env, Path(home)) as shell:
                return [shell.run(line) for line in lines]

    def test_a_line_sees_what_the_line_above_it_set(self) -> None:
        self.assertEqual(self.run_lines("export SEAT=ada", 'echo "$SEAT"'), [(0, ""), (0, "ada\n")])

    def test_the_status_is_the_one_of_the_line(self) -> None:
        self.assertEqual(self.run_lines("echo no; false", "true"), [(1, "no\n"), (0, "")])

    def test_the_terminal_is_80_columns_wide(self) -> None:
        self.assertEqual(self.run_lines("stty size <&1"), [(0, "24 80\n")])

    def test_a_question_gets_no_answer(self) -> None:
        self.assertEqual(self.run_lines("read -r answer || echo none"), [(0, "none\n")])


class CannedShell:
    """Answers each line from a table, and keeps what it was asked."""

    def __init__(self, answers: dict[str, tuple[int, str]]) -> None:
        self.answers = answers
        self.asked: list[str] = []

    def run(self, line: str) -> tuple[int, str]:
        self.asked.append(line)
        return self.answers[line]


class RunPageTests(unittest.TestCase):
    def test_a_scene_shows_its_lines_and_hides_the_ones_before(self) -> None:
        shell = CannedShell({"ljos file x": (0, "demo-x1y2\n"), "ljos show demo-x1y2": (0, "demo-x1y2  TODO  x\n")})
        page = Page({"show": Scene(("ljos show demo-1",), before=("ljos file x",))})
        blocks = run_page(page, shell, str)
        self.assertEqual(blocks, {"show": "$ ljos show demo-1\ndemo-1  TODO  x\n"})
        self.assertEqual(shell.asked, ["ljos file x", "ljos show demo-x1y2"])

    def test_a_line_that_fails_stops_the_run_unless_the_page_is_about_that(self) -> None:
        shell = CannedShell({"ljos finish": (1, "signoff: a step is open\n")})
        with self.assertRaisesRegex(SystemExit, "exited 1"):
            run_page(Page({"end": Scene(("ljos finish",))}), shell, str)
        refused = Page({"end": Scene(("ljos finish",), refused=("ljos finish",))})
        self.assertEqual(run_page(refused, shell, str), {"end": "$ ljos finish\nsignoff: a step is open\n"})

    def test_a_refusal_that_no_longer_happens_stops_the_run(self) -> None:
        shell = CannedShell({"ljos finish": (0, "done\n")})
        with self.assertRaisesRegex(SystemExit, "exited 0"):
            run_page(Page({"end": Scene(("ljos finish",), refused=("ljos finish",))}), shell, str)


if __name__ == "__main__":
    unittest.main()
