"""What the how-to pages show: the lines a reader types, page by page.

`run_scenes.py` runs these lines, and `gen_samples.py` writes them with their
answers between the `ljos-sample` markers of each page. A page is one scratch
seat with a tracker, a deed store and a memory writer of its own. One shell
runs its scenes from top to bottom, so a block can use what the block above it
stored, and an `export` holds for the rest of the page.

A line names a ticket or a memory the way the page shows it, such as `demo-1`
or `a6ae2751`. The runner keeps the real id beside each of these names.
"""

from __future__ import annotations

from typing import NamedTuple


class Scene(NamedTuple):
    """One console block. The lines of `before` run first and stay off the page."""

    shown: tuple[str, ...]
    before: tuple[str, ...] = ()
    # Shown lines that exit with an error, because the page is about that.
    refused: tuple[str, ...] = ()


class Page(NamedTuple):
    """The scenes of one page, by the name in their markers."""

    scenes: dict[str, Scene]
    # Files of this checkout that the lines read, by their path in the seat's
    # working directory.
    files: dict[str, str] = {}
    # Programs the lines call beyond those every seat has.
    programs: tuple[str, ...] = ()
    # A page that makes the stores by hand starts without them.
    onboard: bool = True


_RELEASE = "docs/examples/workflows/release.org"
_RELEASE_PAGE = "docs/examples/workflows/release-public.org"
# Neither ends a sign-off whose steps are open.
_SIGNOFF = ("ljos consensus demo-10 --quorum 2", "ljos finish demo-10")


def _runner(name: str) -> Scene:
    """One runner set up, and the doctor row that says so."""
    return Scene(
        (
            f"ljos onboard --harness {name}",
            f"ljos doctor --all | grep 'runner mcp.*{name}'",
        )
    )


PAGES: dict[str, Page] = {
    "getting-started": Page(
        {
            "first-screen": Scene(("ljos",)),
            "offboard": Scene(
                ("ljos offboard",),
                before=("ljos onboard --harness claude",),
            ),
            "uninstall": Scene(("ljos uninstall --dry-run",)),
        }
    ),
    "howto-by-hand": Page(
        {
            # The page has the lines of `before` in shell blocks of their own.
            "by-hand-tracker": Scene(
                ("ljos doctor --all | grep tickets",),
                before=(
                    'mkdir -p "$HOME/tracker/Software"',
                    "printf 'prefix = \"Software\"\\n' > \"$HOME/tracker/vissue.toml\"",
                    'git -C "$HOME/tracker" init -q',
                    'export VISSUE_ROOT="$HOME/tracker"',
                ),
            ),
            "by-hand-deeds": Scene(
                ("ljos doctor --all | grep deeds",),
                before=('mkdir -p -m 700 "${XDG_DATA_HOME:-$HOME/.local/share}/deedar/store"',),
            ),
            "by-hand-check": Scene(
                (
                    'ljos file "First ticket" -p demo',
                    "ljos ready -p demo",
                )
            ),
        },
        onboard=False,
    ),
    "howto-command-check": Page(
        {
            "push-branches": Scene(
                ("ljos policy -- git push origin release",),
                before=(
                    "git init -q .",
                    "printf 'consensus_branches = [\"main\", \"release\"]\\n' > ljos.toml",
                    # The check judges a runner's push and leaves a person's alone.
                    "export CLAUDE_CODE_SESSION_ID=0199a1b2-claude-session-one",
                ),
            ),
        }
    ),
    "howto-eb-stack": Page(
        {
            "bump-plan": Scene(
                (
                    "ljos bump-plan out --project demo --parent demo-1 --dry-run",
                    "ljos bump-plan out --project demo --parent demo-1",
                    "ljos ready -p demo",
                ),
                before=('ljos file "Bump eOn to foss 2026.1" -p demo',),
            ),
            "findings": Scene(
                (
                    "ljos findings out/campaign.json",
                    "ljos findings out/campaign.json --remember --issue demo-1",
                )
            ),
        },
        files={
            "out/campaign.json": "docs/examples/eb-stack/out/campaign.json",
            "out/locks/default.lock.json": "docs/examples/eb-stack/out/locks/default.lock.json",
            "out/package.sbom.cdx.json": "docs/examples/eb-stack/out/package.sbom.cdx.json",
        },
    ),
    "howto-graphify": Page(
        {
            "graphify-recall": Scene(
                ("ljos recall demo-1",),
                before=(
                    "git init -q .",
                    'ljos file "MultiHeadAttention and LayerNorm" -p demo',
                ),
            ),
        },
        files={"graphify-out/graph.json": "crates/ljos-cli/tests/fixtures/graphify/graph.json"},
    ),
    "howto-mail": Page(
        {
            "mail-write": Scene(
                (
                    "ljos group ops --add alice --add bob",
                    'ljos send bob "the build is red" --interrupt',
                    "LJOS_SEAT=bob ljos inbox",
                    'LJOS_SEAT=bob ljos reply f8b725a9 "looking"',
                    "ljos inbox",
                ),
                before=('LJOS_SEAT=bob ljos remember "The build host is quiet at night."',),
            ),
            "mail-wake": Scene(
                (
                    "LJOS_SEAT=bob ljos wake --command 'ljos inbox >> ~/bob.log'",
                    "ljos wake bob --fire",
                    'ljos send bob "the build is green"',
                )
            ),
        }
    ),
    "howto-memory": Page(
        {
            "memory-retire": Scene(
                (
                    'ljos search "lexical default"',
                    "ljos forget a6ae2751 --why deed-review-2026-09",
                    'ljos search "lexical default"',
                ),
                before=('ljos remember "The lexical default is Borda."',),
            ),
        }
    ),
    "howto-personas": Page(
        {
            "personas-spawn": Scene(
                ("ljos agents --harness grok",),
                before=(
                    'ljos persona reviewer --anchor 0.2 --view "Reads for what breaks in production."',
                ),
            ),
        }
    ),
    "howto-runner": Page(
        {
            "runner-claude": _runner("claude"),
            "runner-cursor": _runner("cursor"),
            "runner-codex": _runner("codex"),
            "runner-protocol": Scene(
                (
                    "ljos protocol --full > instructions.md",
                    "head -n 5 instructions.md",
                )
            ),
        }
    ),
    "howto-vote": Page(
        {
            "vote-personas": Scene(
                (
                    'ljos persona reviewer --anchor 0.2 --view "Reads for what breaks in production." --about release',
                    'ljos persona reader --anchor 0.8 --view "Reads as a first-time user of the docs." --about docs',
                    "ljos brief reviewer demo-1 | head -n 2",
                ),
                before=('ljos file "Ship the release docs?" -p demo',),
            ),
            "vote-ballots": Scene(
                (
                    "ljos vote demo-1 --for hold --used none --as reviewer",
                    "ljos vote demo-1 --for ship --used none --as reader",
                    "ljos vote demo-1 --for ship --confidence 0.8 --used none",
                    "ljos consensus demo-1 | grep -E '^(verdict|dissent|settle)'",
                )
            ),
            "vote-settle": Scene(
                (
                    "ljos-consensus settle --issue demo-1 --susceptibility 0.8"
                    ' --trust \'[["reviewer","reader",0.9]]\' | head -n 9',
                )
            ),
            "vote-trust": Scene(("ljos trust reviewer reader 0.9 --why deed-postmortem-2026-09",)),
        },
        programs=("ljos-consensus",),
    ),
    "howto-workflow": Page(
        {
            "workflow-define": Scene((f"ljos workflow define {_RELEASE}",)),
            "workflow-start": Scene(
                (
                    'ljos file "Release 1.2.0" -p demo',
                    "ljos workflow --start release demo-1 --var version=1.2.0",
                )
            ),
            "workflow-state": Scene(("ljos workflow demo-1", "ljos ready")),
            "workflow-blocker": Scene(
                (
                    'ljos file "CI failed on the tag step" --parent demo-6',
                    'ljos file "Wait for the mirror" -p demo',
                    "ljos block demo-6 --on demo-12",
                )
            ),
            "workflow-signoff": Scene(
                _SIGNOFF,
                refused=_SIGNOFF,
            ),
            "workflow-revise": Scene(("ljos workflow revise release --from demo-1",)),
            "workflow-render": Scene(
                (
                    f"ljos workflow render release --file {_RELEASE} --out {_RELEASE_PAGE}",
                    f"ljos workflow render release --file {_RELEASE} --out {_RELEASE_PAGE} --check",
                )
            ),
        },
        files={_RELEASE: _RELEASE},
    ),
}
