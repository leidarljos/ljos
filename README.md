# ljos

**What does this seat do next?**
A seat is the name one agent works under.
`ljos` gives each seat a memory that outlives the session, and gives all seats one ticket queue.
Both are plain files on your machine, and both come back to the agent when it starts work.

- You write a lesson once, and the agent gets it when a prompt bears on it. Claude Code and Codex get it before the model reads the prompt, Cursor with the first tool result.
- No model writes or rewrites a lesson, or picks one from a transcript. The sentence is stored as written, and every store is a file a person can open.
- A ticket has one holder. A second agent that claims it is refused, and the refusal names the holder.
- A risky command, such as a force push, gets a warning with the name of its rule. The command still runs: `ljos` is not a sandbox.
- `ljos onboard` connects Claude Code, Cursor and Codex, whichever are installed. It gives each one hooks, a skill and a Model Context Protocol (MCP) server.

[//]: # ([[[cog import ljos_version as v; v.lines("These notes describe ljos {version}.")]]])
These notes describe ljos 1.4.0.
[//]: # ([[[end]]])

Docs: https://leidarljos.github.io/ljos/

| Page | What it answers |
|---|---|
| [What `ljos` does](https://leidarljos.github.io/ljos/introduction.html) | Every feature, and every measured number with its method |
| [Getting started](https://leidarljos.github.io/ljos/getting-started.html) | Install, a lesson, a ticket, a second seat |
| [How-to guides](https://leidarljos.github.io/ljos/howto.html) | One task a page: runners, two agents on one repository, memory, votes, handover |
| [Reference](https://leidarljos.github.io/ljos/reference.html) | Commands, MCP tools, hooks, rules and variables |
| [Explanation](https://leidarljos.github.io/ljos/explanation.html) | Why the design is what it is |
| [How `ljos` compares](https://leidarljos.github.io/ljos/compare.html) | Other memory tools and trackers, and when to use one of them |

## Install and first minute

`ljos` runs on Linux and macOS, on x86_64 and aarch64.
On Windows it runs inside the Windows Subsystem for Linux (WSL), which is untested.

<!-- ljos-quickstart:start -->
```
curl -fsSLO https://github.com/leidarljos/ljos/releases/latest/download/install.sh && sh install.sh
export PATH="$HOME/.local/bin:$PATH"
cd "$HOME"
git config --global user.name "Your Name"
git config --global user.email "you@example.com"
ljos doctor
ljos remember "The lexical default is BM25+. It beat BM25 by two points on turns."
ljos search "lexical default"
ljos file "Pick a codec" -p demo
```

`ljos remember "LESSON"` prints the lesson with the first eight characters of its id, and `ljos search "QUERY"` finds it.
`ljos file` prints the new ticket's id, its `project:` and its file.

<!-- BEGIN ljos-sample tutorial-search -->
```text
$ ljos remember "The lexical default is BM25+. It beat BM25 by two points on turns."
ljos: no seat was named and this write uses ada, so run `export LJOS_SEAT=NAME`.
remembered (lesson): The lexical default is BM25+. It beat BM25 by two points on
turns.
  id a6ae2751, next review 2026-11-12 21:40 +00:00
saved as a standing lesson; run `ljos search "QUERY"` to read it
$ ljos search "lexical default"
matched by words (encoder not installed), so read
https://leidarljos.github.io/ljos/getting-started.html#install or run
`ljos doctor`.
shown 1 of 1.
This seat's rows come first.

lesson, today
  The lexical default is BM25+. It beat BM25 by two points on turns.
  place 1, 2 of 2 checks, id a6ae2751
```
<!-- END ljos-sample tutorial-search -->

The installer checks each download against its published SHA-256 sum, sets up the stores, and runs `ljos onboard` for the coding runners it finds.
`ljos offboard` and `ljos uninstall` undo that.

`ljos doctor` prints a row for each problem, and `ljos is ready: memory, tracker and command guard work` when there is none.
`ljos doctor --all` prints every row.
On a first run it may print these three:

- `seat source` says where your seat name comes from. A write takes your login name until `LJOS_SEAT` sets one.
- `sitting gate` says `not active here` when no agent opened the shell.
- `encoder` is about the local program that lets a search match by meaning. When it is not installed, an `encoder` row follows and names the install command this machine can run.

Without the encoder, `ljos search` says `matched by words (encoder not installed)`.
A query that shares no word with a lesson prints `Nothing matched "which fusion". Try a shorter query, such as: ljos search fusion`.

With `cargo-binstall` instead of the installer:

```
cargo binstall --locked ljos packset deedar-cli claimdag-cli vissue-cli vissue-mcp ljos-policyd ljos-consensus
ljos onboard
```
<!-- ljos-quickstart:end -->

## Measurements

- The tool list takes 11,577 tokens for the 22 core Model Context Protocol (MCP) tools, against 26,634 for all 60 ([count](measurements/mcp-size.txt)).
- The prompt hook, which finds the lessons for a prompt, takes 139.1 ms at the median with 10,000 lessons stored ([run](measurements/hook-latency.txt)).
- The duplicate check merged none of 186 pairs of different lessons and found 12 of 78 duplicate pairs ([run](measurements/lesson-duplicates.txt)).
- On LongMemEval_S, a public benchmark of questions about long chats, the word ranking has a [row per question](https://huggingface.co/datasets/rgoswami/ljos-longmemeval-s), and `sh bench/hf/run.sh` repeats it. It scores retrieval, not answers.

## The MCP server

`ljos-mcp` serves the `ljos` commands to an agent as tools.
By default it lists twenty-two core tools, each with the prefix `ljos_`: `rule`, `prefer`, `remember`, `search`, `start`, `guard_check`, `file`, `options`, `note`, `recall`, `show`, `ready`, `sitting`, `finish`, `claim`, `release`, `send`, `inbox`, `reply`, `vote`, `consensus` and `doctor`.
That is 11,577 tokens for the core set against 26,634 for all sixty, which `LJOS_MCP_TOOLS=all` lists.
[One server can serve every window](https://leidarljos.github.io/ljos/howto-shared-server.html) of a machine.
The MCP Registry checks this line on the crates.io page of `ljos`:

- mcp-name: io.github.leidarljos/ljos

## Questions, changes, licence

Questions and bugs go to [GitHub issues](https://github.com/leidarljos/ljos/issues). [CONTRIBUTING.md](CONTRIBUTING.md) covers changes, [CITATION.cff](CITATION.cff) says how to cite `ljos`, and [LICENSE](LICENSE) holds the licence.
