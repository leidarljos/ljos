:description: Wire ljos into a Model Context Protocol (MCP) runner, an editor or a shell-only agent. Show the seat in the status bar.
:cover: https://leidarljos.github.io/ljos/_static/og.png

=======================
Connect an agent runner
=======================


Claude Code
===========

One command writes the config Claude Code reads.

.. code:: console

   $ ljos onboard --harness claude

It writes the MCP server into ``~/.claude.json``, the hooks into ``~/.claude/settings.json``, and the skill into ``~/.claude/skills``.
Other keys in ``~/.claude.json`` stay.
The command does not need the ``claude`` program.
It prints each file and the next command.
Run it again and those files stay as they are.

.. code:: console

   $ ljos doctor --all

The runner mcp row names claude when the server is registered.

Cursor
======

One command writes the config Cursor reads.
The IDE and the ``agent`` command read the same files.

.. code:: console

   $ ljos onboard --harness cursor

It writes the MCP server into ``~/.cursor/mcp.json``, the hooks into ``~/.cursor/hooks.json``, and the skill into ``~/.cursor/skills``.
Other servers in ``mcp.json`` stay.
It prints each file and the next command.
Run it again and those files stay as they are.

.. code:: console

   $ ljos doctor --all

The runner mcp row names cursor when the server is registered.

Codex
=====

One command writes the config Codex reads.

.. code:: console

   $ ljos onboard --harness codex

It writes the MCP server into ``~/.codex/config.toml``, the hooks into ``~/.codex/hooks.json``, and the skill into ``~/.agents/skills``.
Other tables in ``config.toml`` stay.
It prints each file and the next command.
Run it again and those files stay as they are.
Codex runs a hook only after you trust it.
Open ``/hooks`` and trust each ljos hook.
Trust it again after an upgrade rewrites one.

.. code:: console

   $ ljos doctor --all

The runner mcp row names codex when the server is registered.
Until the hooks are trusted, the hook trust row says to open ``/hooks``.

Another runner
==============

Claude Code, Cursor and Codex are the three sections above.
One entry, for any other runner that speaks the Model Context Protocol (MCP)
over stdio:

.. code:: console

   $ ljos onboard --harness json
   {"mcpServers": {"ljos": {"type": "stdio", "command": "ljos-mcp", "args": [], "env": {}}}}

``ljos onboard`` with no ``--harness`` onboards every runner it finds, at a terminal or in a pipe, and a pipe prints that JSON on stdout with the setup lines on stderr.
The tracker and deed store are set up.
Outside a temporary home, the memory writer is set up too.
Under a temporary home, memory is off unless ``PACKSET_URL`` names a pack or a writer port is set.
``ljos onboard --harness json`` prints the JSON alone and leaves those stores unchanged.
Paste it where the runner keeps its MCP servers.

Each window that uses such an entry starts a server of its own.
:doc:`Run one server for every window <howto-shared-server>` sets up one server for all of them.

The server stays up when ``packsetd`` restarts and while the client is quiet.
A line that is not JSON, an unknown method, a missing tracker, a missing seat, or a busy pack is one line and names the command that fixes it.
``ljos_show`` reads a ticket the way ``ljos show`` does.

The ``env`` is empty on
purpose. The server does not take the seat from the client that connects.
Set ``LJOS_SEAT`` in that entry's ``env``, or a ``seat=`` line in
``~/.config/ljos/env``, or a row in ``~/.config/ljos/seats.toml`` for reads; writes on a shared ljos mcp server still take ``seat`` in the tool arguments or a stamped runner session.
A shell the runner opens finds its seat through ``LJOS_SEAT`` when that is set.
The process tree is not a seat. With ``LJOS_SEAT`` unset, Claude Code, Codex and Cursor each take a seat from the session id the runner stamps.
Two sessions are ``claude-`` and a short id, not one shared ``claude``.
Mail from one names that session, so the other can answer it.
Search and recall keep the runner's lessons together. The bare runner name is the family, and every session of that runner reads it.
Set ``LJOS_SEAT`` when the sessions should sit as one seat.
``ljos seat`` prints the name in use.
The how-to :doc:`Run two agents on one repository <howto-agents>` is two sessions mailing each other and splitting the tickets.

.. code:: console

   $ ljos seat
   seat    none
   holder  none
   source  no seat is set; reads use every seat
   pick    Set LJOS_SEAT with `export LJOS_SEAT=NAME`.

A read with no seat named looks at every seat. Set one with ``export LJOS_SEAT=ada``.
After a client connects, ``ljos seat`` in that server's environment still
reads ``LJOS_SEAT``. The name the client sent is not the source. A write
with none set uses the login name, or a short stable name when that login is missing, and the first write says to set ``LJOS_SEAT``.

The protocol goes where the agent reads its instructions: ``ljos protocol``
prints it, the server serves the same text at ``ljos://protocol`` and names
it in its instructions, so a runner that loads neither skills nor
resources still reads it first. Most tool descriptions open with when to
call it.

A runner that registers servers by a command of its own, or reads them
from a config file, can be described once in
``~/.config/ljos/harnesses.toml`` and onboarded in one verb.
Write the tables into that file first, or run ``ljos onboard --example``,
which prints them. Until the name is in the file,
``ljos onboard --harness`` for that name exits 1 and the line says to run
``ljos onboard --example``.
``ljos onboard --example`` prints this shape:

.. code:: toml

   [[harness]]
   name = "runner-with-a-command"
   register = ["runner", "mcp", "add", "-s", "user", "ljos", "--", "{server}"]
   registered = ["runner", "mcp", "get", "ljos"]
   skills = "~/.runner/skills"

   [[harness]]
   name = "runner-with-a-config-file"
   config = "~/.other/config.toml"
   marker = "[mcp_servers.ljos]"
   snippet = "\n[mcp_servers.ljos]\ncommand = \"{server}\"\nargs = []\n"
   skills = "~/.other/skills"

.. code:: console

   $ ljos onboard --harness runner-with-a-command
   ok  runner-with-a-command mcp   ran runner mcp add -s user ljos -- ljos-mcp
   ok  skill   wrote /home/you/.runner/skills/ljos/SKILL.md

``--dry-run`` reports what would be written. The name ``runner`` in the example
is not a program. Until that program is on ``PATH``, the mcp line is
``no`` and says ``runner is not on PATH and must be installed, so run `ljos onboard --harness runner-with-a-command`.``
That is the command to run after the program is installed, and this
command exits 1. The skill line can still be ``ok``.
The example file also passes ``XDG_RUNTIME_DIR`` for a runner that rebuilds its
environment.

The command harness runs a hook only after you trust it. After ``ljos onboard --harness codex``,
open ``/hooks`` and trust each ljos hook before it runs.
Trust it again after an upgrade rewrites one. Until then the hook does not run,
and policyd sees none of the command harness's commands. ``ljos doctor`` reports an untrusted hook when
the trust file has no ``trusted_hash``, or is older than the hooks file.

The example carries the runners this seat has carried through one piece
of work, each in the shape it takes the server: a runner with an ``mcp add`` of its own by that command; a runner with a TOML config
by a table appended to it; ``opencode`` and ``omp`` by a JSON pointer set in
their MCP file; ``hermes`` by its ``mcp add`` with the tool question
answered. The same verb takes ``cursor`` (the IDE and the ``agent`` CLI share
``~/.cursor/mcp.json``), ``windsurf``, ``zed``, ``vscode``, ``claude-desktop``,
``gemini``, ``amazonq`` and ``kiro``. Copy the tables for the runners on the
machine into ``harnesses.toml``, then one verb each:

.. code:: console

   $ for h in opencode hermes omp; do ljos onboard --harness $h; done
   $ ljos doctor --all | grep runner
   ok  runner mcp  opencode: ljos registered
   ok  runner hook opencode: plugin /home/you/.config/opencode/plugins/ljos.ts
   ok  runner skill    opencode: /home/you/.config/opencode/skills/ljos/SKILL.md
   ok  runner mcp  hermes: ljos registered
   ok  runner skill    hermes: /home/you/.hermes/skills/ljos/SKILL.md
   ...

A runner with a hooks file (``hooks`` in its table) takes the memory hook
too; for the others the skill and the ``ljos://protocol`` resource carry
what the seat knows, and the sitting's island brings the memories in.

Seat a shell-only agent
=======================

Example Host runs shell commands on a Linux box. It is not an MCP runner and
it has no command hook, so the env file names its seat.

.. BEGIN ljos-sample shell-hook

.. code:: console

   $ ljos onboard --harness example-host --skills ~/.example-host/skills
   ok  skill   wrote /home/you/.example-host/skills/ljos/SKILL.md
   ok  env wrote /home/you/.config/ljos/example-host.env; source /home/you/.config/ljos/example-host.env
   $ source ~/.config/ljos/example-host.env
   $ echo "$prompt" | ljos hook --prompt
   label prompt-origin: not stored as the person's words (parent process is `bash`,
   not a known runner)
   $ ljos policy -- git push --force

.. END ljos-sample shell-hook

The label is the shell that ran the pipe. Bash is not a known runner, so the prompt is not stored as the person's words.
``--skills DIR`` writes the protocol there. ``ljos onboard --harness shell --skills DIR``
is the same shape under the name ``shell``. The env file sets
``LJOS_SEAT`` to the runner's name. Nothing is registered as an MCP server
or a hook. ``ljos hook`` and ``ljos policy`` exit 0 on every answer, and a rule
that fires is one ``warning:`` or ``allow\twarn`` line in the text. The command runs either way;
``--fail-on-deny`` exits 1 only on the cloud seat push rule.

Give an agent the protocol without a runner
===========================================

.. code:: console

   $ ljos protocol --full > instructions.md

The text is plain markdown: which store answers which question, the order
of verbs before, during and after the work, and the refusals worth knowing.
Put it where the agent reads its instructions.

Show the seat in the status bar
===============================

In ``~/.grok/config.toml``:

.. code:: toml

   [ui.status_line]
   type = "command"
   command = "ljos statusline"

In ``~/.claude/settings.json``:

.. code:: json

   {"statusLine": {"type": "command", "command": "ljos statusline"}}

The row reads the seat, the issue the conversation has open, and the claims due
for review. With no seat set, it shows ``none``. A session's line is cached
for fifteen seconds. A pack that does not answer in 300 ms shows as
``pack down``.
