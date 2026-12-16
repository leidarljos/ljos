#!/usr/bin/env python3

import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

from check_export_sync import exports_match_changes, rst_words

ROOT = pathlib.Path(__file__).resolve().parents[2]
ABSENT_COMMIT = "1" * 40


def git_env_without_auto_maintenance() -> dict[str, str]:
    """Environment for git commands in the shallow export clone.

    `maintenance.auto` defaults to true, so `git fetch` runs
    `git maintenance run --auto`. `maintenance.autoDetach` defaults to true
    and `gc.autoDetach` is the fallback, so the child detaches. On the
    geometric strategy that child runs `git commit-graph write --split` into
    `.git/objects/info/commit-graphs` after `git fetch` returns, and
    `shutil.rmtree` raises `ENOTEMPTY`. `maintenance.auto=false` skips the
    child. `gc.auto=0` skips it when `maintenance.auto` is unset.
    `fetch.writeCommitGraph=false` leaves the split graph write off for
    `git fetch`. `maintenance.autoDetach=false` and `gc.autoDetach=false`
    finish a run that still starts before `git fetch` returns. The pairs are
    appended through `GIT_CONFIG_COUNT`, `GIT_CONFIG_KEY_<n>` and
    `GIT_CONFIG_VALUE_<n>`.
    """
    env = os.environ.copy()
    try:
        count = int(env.get("GIT_CONFIG_COUNT", "0"))
    except ValueError:
        count = 0
    settings = (
        ("gc.auto", "0"),
        ("gc.autoDetach", "false"),
        ("maintenance.auto", "false"),
        ("maintenance.autoDetach", "false"),
        ("fetch.writeCommitGraph", "false"),
    )
    for key, value in settings:
        env[f"GIT_CONFIG_KEY_{count}"] = key
        env[f"GIT_CONFIG_VALUE_{count}"] = value
        count += 1
    env["GIT_CONFIG_COUNT"] = str(count)
    return env


class ExportSyncTests(unittest.TestCase):
    def test_committed_rst_drift_is_refused(self) -> None:
        base = "any project name is checked before a file is written".split()
        exported = "any safe project name is checked before a file is written".split()

        self.assertFalse(exports_match_changes(base, base, base, exported))

    def test_matching_edits_are_accepted(self) -> None:
        base = "the tracker and deed store are set up".split()
        updated = "the tracker is set up".split()

        self.assertTrue(exports_match_changes(base, updated, base, updated))

    def test_a_marker_moved_out_of_its_paragraph_changes_no_words(self) -> None:
        if shutil.which("pandoc") is None:
            self.skipTest("pandoc is not on PATH")
        joined = b"Flags.\n\nask\nwake --clear\n.. END ljos-help-flags\n\nMore.\n"
        apart = b"Flags.\n\nask\nwake --clear\n\n.. END ljos-help-flags\n\nMore.\n"

        self.assertEqual(rst_words(joined), rst_words(apart))
        self.assertEqual(rst_words(apart), ["Flags", "ask", "wake", "clear", "More"])

    def test_new_rst_matching_its_export_is_accepted(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            fixture = pathlib.Path(directory)
            repo = fixture / "repo"
            base_export = fixture / "base-export"
            head_export = fixture / "head-export"
            (repo / "docs/source").mkdir(parents=True)
            base_export.mkdir()
            head_export.mkdir()
            subprocess.run(["git", "init", "--quiet", str(repo)], check=True)
            subprocess.run(
                ["git", "-C", str(repo), "config", "user.name", "Docs Test"],
                check=True,
            )
            subprocess.run(
                ["git", "-C", str(repo), "config", "user.email", "docs@example.test"],
                check=True,
            )
            (repo / "docs/source/a.rst").write_text("hello world\n")
            (base_export / "a.rst").write_text("hello world\n")
            (head_export / "a.rst").write_text("hello world\n")
            subprocess.run(["git", "-C", str(repo), "add", "."], check=True)
            subprocess.run(
                ["git", "-C", str(repo), "commit", "--quiet", "-m", "base"],
                check=True,
            )
            base = subprocess.run(
                ["git", "-C", str(repo), "rev-parse", "HEAD"],
                check=True,
                capture_output=True,
                text=True,
            ).stdout.strip()
            (repo / "docs/source/b.rst").write_text("new page\n")
            (head_export / "b.rst").write_text("new page\n")
            subprocess.run(["git", "-C", str(repo), "add", "."], check=True)
            subprocess.run(
                ["git", "-C", str(repo), "commit", "--quiet", "-m", "head"],
                check=True,
            )
            checked = subprocess.run(
                [
                    "python3",
                    str(ROOT / "docs/scripts/check_export_sync.py"),
                    "--root",
                    str(repo),
                    "--base-ref",
                    base,
                    "--head-ref",
                    "HEAD",
                    "--base-export",
                    str(base_export),
                    "--head-export",
                    str(head_export),
                ],
                capture_output=True,
                text=True,
            )

        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)

    def test_only_checks_the_named_pages(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            fixture = pathlib.Path(directory)
            repo = fixture / "repo"
            base_export = fixture / "base-export"
            head_export = fixture / "head-export"
            (repo / "docs/source").mkdir(parents=True)
            base_export.mkdir()
            head_export.mkdir()
            subprocess.run(["git", "init", "--quiet", str(repo)], check=True)
            for page in ["a.rst", "b.rst"]:
                (repo / "docs/source" / page).write_text("hello world\n")
                (base_export / page).write_text("hello world\n")
                (head_export / page).write_text("hello world\n")
            (head_export / "a.rst").write_text("hello new world\n")
            subprocess.run(["git", "-C", str(repo), "add", "."], check=True)
            subprocess.run(
                [
                    "git",
                    "-C",
                    str(repo),
                    "-c",
                    "user.name=Docs Test",
                    "-c",
                    "user.email=docs@example.test",
                    "commit",
                    "--quiet",
                    "-m",
                    "base",
                ],
                check=True,
            )

            def check(page: str) -> int:
                return subprocess.run(
                    [
                        "python3",
                        str(ROOT / "docs/scripts/check_export_sync.py"),
                        "--root",
                        str(repo),
                        "--base-ref",
                        "HEAD",
                        "--head-ref",
                        "HEAD",
                        "--base-export",
                        str(base_export),
                        "--head-export",
                        str(head_export),
                        "--only",
                        f"docs/source/{page}",
                    ],
                    capture_output=True,
                ).returncode

            self.assertEqual(check("a.rst"), 1)
            self.assertEqual(check("b.rst"), 0)

    def test_shallow_topic_clone_fetches_develop_for_comparison(self) -> None:
        self.assert_shallow_topic_clone_resolves_the_merge_base()

    def test_shallow_topic_clone_ignores_the_callers_compare_base(
        self,
    ) -> None:
        # DOCS_EXPORT_COMPARE_BASE names a commit the depth-1 clone does
        # not have.
        with mock.patch.dict(os.environ, {"DOCS_EXPORT_COMPARE_BASE": ABSENT_COMMIT}):
            self.assert_shallow_topic_clone_resolves_the_merge_base()

    def assert_shallow_topic_clone_resolves_the_merge_base(self) -> None:
        env = git_env_without_auto_maintenance()
        with tempfile.TemporaryDirectory() as directory:
            fixture = pathlib.Path(directory)
            bare = fixture / "repo.git"
            clone = fixture / "clone"
            subprocess.run(
                ["git", "clone", "--quiet", "--bare", str(ROOT), str(bare)],
                check=True,
                env=env,
            )
            tree = subprocess.run(
                ["git", "-C", str(ROOT), "rev-parse", "HEAD^{tree}"],
                check=True,
                capture_output=True,
                text=True,
                env=env,
            ).stdout.strip()
            commit_env = env.copy()
            commit_env["GIT_AUTHOR_NAME"] = "Docs Test"
            commit_env["GIT_AUTHOR_EMAIL"] = "docs@example.test"
            commit_env["GIT_COMMITTER_NAME"] = "Docs Test"
            commit_env["GIT_COMMITTER_EMAIL"] = "docs@example.test"
            commit_env["GIT_AUTHOR_DATE"] = "2020-01-01T00:00:00Z"
            commit_env["GIT_COMMITTER_DATE"] = "2020-01-01T00:00:00Z"

            def commit_on_tree(message: str, parent: str | None) -> str:
                command = ["git", "--git-dir", str(bare), "commit-tree", tree]
                if parent is not None:
                    command.extend(["-p", parent])
                command.extend(["-m", message])
                return subprocess.run(
                    command,
                    check=True,
                    capture_output=True,
                    text=True,
                    env=commit_env,
                ).stdout.strip()

            # These commits share the caller's tree. develop sits two
            # commits above one fork, and the topic sits three commits above
            # it, so HEAD^, HEAD^^, origin/develop and origin/develop^ in the
            # clone are not the fork. HEAD~3 and origin/develop~2 are the
            # fork, so this graph cannot tell them from the merge base. The
            # merge base of the topic and develop is the fork.
            fork = commit_on_tree("fork", None)
            develop_parent = commit_on_tree("develop_parent", fork)
            develop = commit_on_tree("develop", develop_parent)
            topic_grandparent = commit_on_tree("topic_grandparent", fork)
            topic_parent = commit_on_tree("topic_parent", topic_grandparent)
            topic = commit_on_tree("topic", topic_parent)
            commits = (
                fork,
                develop_parent,
                develop,
                topic_grandparent,
                topic_parent,
                topic,
            )
            self.assertEqual(len(set(commits)), 6, commits)
            subprocess.run(
                [
                    "git",
                    "--git-dir",
                    str(bare),
                    "update-ref",
                    "refs/heads/develop",
                    develop,
                ],
                check=True,
                env=env,
            )
            subprocess.run(
                [
                    "git",
                    "--git-dir",
                    str(bare),
                    "update-ref",
                    "refs/heads/topic",
                    topic,
                ],
                check=True,
                env=env,
            )
            subprocess.run(
                [
                    "git",
                    "--git-dir",
                    str(bare),
                    "symbolic-ref",
                    "HEAD",
                    "refs/heads/topic",
                ],
                check=True,
                env=env,
            )
            refs = subprocess.run(
                [
                    "git",
                    "--git-dir",
                    str(bare),
                    "for-each-ref",
                    "--format=%(refname)",
                ],
                check=True,
                capture_output=True,
                text=True,
                env=env,
            ).stdout.splitlines()
            for ref in refs:
                if ref in {"refs/heads/develop", "refs/heads/topic"}:
                    continue
                subprocess.run(
                    ["git", "--git-dir", str(bare), "update-ref", "-d", ref],
                    check=True,
                    env=env,
                )
            subprocess.run(
                [
                    "git",
                    "clone",
                    "--quiet",
                    "--depth",
                    "1",
                    "--branch",
                    "topic",
                    f"file://{bare}",
                    str(clone),
                ],
                check=True,
                env=env,
            )
            shutil.copy(
                ROOT / "docs/scripts/check_docs_export.sh",
                clone / "docs/scripts/check_docs_export.sh",
            )
            # A DOCS_EXPORT_COMPARE_BASE from the caller skips the develop
            # fetch this test checks.
            child_env = {
                key: value
                for key, value in env.items()
                if key != "DOCS_EXPORT_COMPARE_BASE"
            }
            child_env["CHECK_DOCS_EXPORT_REQUIRED"] = "1"
            checked = subprocess.run(
                ["bash", "docs/scripts/check_docs_export.sh", "--resolve-base"],
                cwd=clone,
                env=child_env,
                capture_output=True,
                text=True,
            )
            # The script unshallows the clone, so these walks resolve.
            walks = {
                revision: subprocess.run(
                    ["git", "rev-parse", revision],
                    cwd=clone,
                    capture_output=True,
                    text=True,
                    env=env,
                )
                for revision in ("HEAD^", "HEAD^^", "origin/develop", "origin/develop^")
            }

        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        # A walk that does not resolve exits nonzero and prints its own
        # name, so each walk must exit 0 and print a commit sha. If one of
        # these walks were the fork, a script that printed it in place of
        # the merge base would also pass.
        for revision, walk in walks.items():
            self.assertEqual(walk.returncode, 0, revision + "\n" + walk.stderr)
            commit = walk.stdout.strip()
            self.assertRegex(commit, "^[0-9a-f]{40}$", revision)
            self.assertNotEqual(commit, fork, revision)
        # finish_export.py prints its version line first. The last line is
        # the fork commit, the merge base of the topic and develop.
        self.assertEqual(
            checked.stdout.splitlines()[-1],
            fork,
            checked.stdout + checked.stderr,
        )


if __name__ == "__main__":
    unittest.main()
