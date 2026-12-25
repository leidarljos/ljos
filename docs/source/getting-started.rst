.. [[[cog import ljos_version as v; v.lines("", ":description: A plan is how a seat opens a day's work: one parent, an ordered checklist, and the next unfinished item. This page installs ljos, stores a lesson, opens that plan, and puts a second seat on a ticket. It describes ljos {version}.", ":cover: https://leidarljos.github.io/ljos/_static/og.png", "", "A plan is how a seat opens a day's work: one parent, an ordered checklist, and the next unfinished item. This page installs ljos, stores a lesson, opens that plan, and puts a second seat on a ticket. It describes ljos {version}.", "")]]]

:description: A plan is how a seat opens a day's work: one parent, an ordered checklist, and the next unfinished item. This page installs ljos, stores a lesson, opens that plan, and puts a second seat on a ticket. It describes ljos 1.4.0.
:cover: https://leidarljos.github.io/ljos/_static/og.png

A plan is how a seat opens a day's work: one parent, an ordered checklist, and the next unfinished item. This page installs ljos, stores a lesson, opens that plan, and puts a second seat on a ticket. It describes ljos 1.4.0.

.. [[[end]]]

Do the sections in order. They install ljos, store a lesson, search it, and open a day's work as a plan.
The last section puts a second seat on a single ticket. The how-to guides cover one task each after that.
Mem0 stores memory by running a model over what it ingests. The lesson below is stored as written.
beads keeps a ticket queue in Dolt. The ticket below is an Org heading in a git repository.

Install
=======

Linux and macOS are supported. Windows works through Windows Subsystem for Linux (WSL) and is untested.

.. code:: console

   $ curl -fsSLO https://github.com/leidarljos/ljos/releases/latest/download/install.sh && sh install.sh
   $ export PATH="$HOME/.local/bin:$PATH"

The release is a complete install of ljos, the sibling tools and the encoder.
The installer downloads the encoder model and onboards the coding runners it finds.
Pass ``--no-embed`` to skip the encoder and its model download, or ``--no-onboard`` to register runners later.
If you install Claude Code, Cursor or Codex afterwards, run ``ljos onboard``.
From a checkout, ``sh scripts/install.sh --from-checkout`` installs that checkout instead.

``ljos`` with no arguments says what it is and which commands come first:

.. BEGIN ljos-sample first-screen

.. END ljos-sample first-screen

The second sentence names the seat it would use and where that name came from. A read with no seat named uses every seat.
A binary that is not the installed program prints the install line as well. ``ljos help`` lists the rest.

Shell completion is one line in the shell's startup file. ``install.sh`` prints that line and does not write the file.

.. code:: console

   $ source <(ljos completions bash)

The same line with ``zsh``, or ``ljos completions fish | source`` for fish, is what the script prints for those shells.
PowerShell is ``ljos completions powershell | Out-String | Invoke-Expression`` in the profile.
Elvish is ``eval (ljos completions elvish)`` in ``rc.elv``.
The command reference names the file each shell reads.

The ``install.sh`` attached to the 0.41.1 release asked for ``vissue-cli-<target>.tar.xz``. The 0.41.2 script fetches ``vissue-v<version>-<target>.tar.gz``.
The vissue release publishes ``vissue-v<version>-<target>.tar.gz``.

When the install stops
----------------------

The script names the cause and the command that fixes it.

- There is no network, or the release download fails. Check the connection and run ``sh install.sh`` again. A version you name is ``sh install.sh --version VER``. Archives already on disk are ``sh install.sh --asset-dir DIR``.
- The OS or CPU is not Linux or macOS on x86_64 or aarch64. The script prints one line naming those systems and ``cargo install --locked`` for the seat programs. On Windows, run the script inside WSL.
- ``curl`` or ``wget``, ``tar``, or ``sha256sum`` is missing. On macOS the checksum tool is ``shasum``. The script names the missing tool. Install it and run ``sh install.sh`` again. Programs already unpacked are ``sh install.sh --from-dir DIR``.
- A checksum does not match, or the download stops early. The script stops, deletes the partial file, and says to run ``sh install.sh`` again.
- The install directory is not writable.
  The script names it and ``sh install.sh --bin-dir DIR``.
  An empty or blank ``--bin-dir`` is refused before a program is installed.
  A colon or newline is refused because that directory becomes one ``PATH`` entry.
  A relative directory is normalized before the script checks ``PATH``.
- The install directory is not on ``PATH``.
  The script prints the line for bash (``~/.bashrc``), zsh (``~/.zshrc``), dash (``~/.profile``) and fish (``~/.config/fish/config.fish``).
  Each line uses the absolute install path and quotes it for that shell.
  The script does not edit those files.
  ``--modify-path`` writes ``~/.profile`` and ``~/.bashrc``, and writes ``~/.zshrc`` only when that file already exists.
  The Next line puts that directory on PATH and names the following command.
  With ``--no-onboard`` that command is ``ljos onboard``.
  An install that already ran ``ljos onboard`` names ``ljos doctor``.
  The command guard and shell completion hints print one POSIX line, plus a fish line when fish needs different quoting.
- An older ``ljos`` is earlier on ``PATH``. The script names both binaries and prints the ``export PATH`` line that puts the new one first.
- Running the script again over the same version says it reinstalled that version. An older install says it updated, and names both versions.
- ``--version VER`` or ``--pin REPO=VER`` for a release that does not exist says so, names the releases page, and the command ``sh install.sh --version VER`` or ``sh install.sh --pin REPO=VER``. A version the script itself names, when that release is not published and Rust is not installed, installs the latest release of that program and says so. With Rust installed, it builds that version from source.
- A running ``ljos-mcp`` keeps the previous binary. Restart the assistant, or ``kill`` the pid the script prints, then run ``ljos doctor``.

``ljos onboard`` with no coding tool installed says so.
It still sets up the ticket tracker and deed store.
Outside a temporary home, it also sets up the memory writer.
Under a temporary home, memory is off unless ``PACKSET_URL`` names a pack or a writer port is set.
The line names that setup and ``ljos doctor`` as the next command.
The deed row names its directory and says it is for signed records of finished work.
Install an agent, then run ``ljos onboard``.
``ljos onboard --example`` lists the tools.
A pipe follows the same temporary-home rule, with the Model Context Protocol (MCP) entry as the only text on stdout and the setup lines on stderr.

``ljos offboard`` after a hand edit that it cannot undo names the file and leaves the ljos entry. Edit that file, delete the ljos entry, and run ``ljos offboard`` again.

``ljos uninstall`` while an assistant still points at ljos names that file. Edit it and delete the ljos entry. The programs are still removed. A stub named ``ljos`` answers a hook that a running session cached. Later, upgrade with ``ljos upgrade``. It names a download that failed, a machine with no release archive, and a ``ljos-mcp`` that is still running the previous binary.

The programs go to ``~/.local/bin``. They are ``ljos``, ``ljos-mcp``, ``packset``,
``packsetd``, ``packset-mcp``, ``vissue``, ``vissue-mcp``, ``deedar``, ``claimdag``, ``ljos-policyd`` and ``ljos-consensus``.
An assistant that starts ``ljos mcp`` lists its tools before any of those are running.
No seat, no ``PACKSET_HOME``, and no ``packsetd`` are required for that list.
A search then says to install ``packset`` or to run ``packset ensure``, as a tool error the model can read.
The installer checks each download against its published SHA-256 sum.
It builds from source with ``cargo`` where a platform has no release.
``--no-embed`` leaves out the encoder. Search then matches words, and a search prints ``matched by words (encoder not installed)`` and names the install command ``ljos doctor`` names when that command is a cargo one. When it would be a download run through a shell, the line points at the install page, https://leidarljos.github.io/ljos/getting-started.html#install, and at ``ljos doctor`` instead. An MCP server names that install step on its first such search and leaves it off later searches.

Read the script before you run it. It is ``scripts/install.sh`` in this repository.
It runs ``ljos onboard`` for each coding runner it finds.
With none found, it still sets up the ticket tracker and deed store.
Outside a temporary home, it also sets up the memory writer.
Under a temporary home, memory is off unless ``PACKSET_URL`` names a pack or a writer port is set.

The tracker commits each change, so git needs an identity:

.. code:: console

   $ cd "$HOME"
   $ git config --global user.name "Your Name"
   $ git config --global user.email "you@example.com"
   $ ljos doctor
   warn	seat source	no seat is set; reads use every seat, so run `export LJOS_SEAT=NAME`.
   info	encoder	not installed. Search matches words, so run `cargo install --locked packset-embed`.
   info	sitting gate	not active here: no agent runner is above this shell, so the person's git is not gated; under one, a push onto a protected branch warns until its ticket has a settled consensus
   ok	config	no ljos.toml key and no LJOS_ variable is set; defaults stand
   ljos needs action: 1 row needs action. Optional extras: `ljos doctor --all`.

Without those two commands, ``ljos doctor`` adds a ``warn`` row named ``git identity`` that names them, and a tracker write is refused with the same two commands.
On a clean install with no seat named, that sample's one ``warn`` row is ``seat source``, and the summary says 1 row needs action. The ready line, which names memory, the tracker and the command guard, appears only when no ``warn`` or ``no`` row is printed. The ``encoder`` row is ``info`` and is not part of that count.
Run ``ljos doctor`` from your home directory. In a checkout that has ``.ljos/gates.toml``, the config row names that file.
With no seat named, a ``seat source`` row says no seat is set, that reads use every seat, and how to set ``LJOS_SEAT``.
When the encoder is not installed, an ``encoder`` row follows and names the install command this machine can run. That is ``cargo binstall --locked packset-embed`` when cargo-binstall is installed, ``cargo install --locked packset-embed`` when cargo is, and the release install line otherwise. The sample shows the cargo line.
A writer with no encoder binary is not described as loading, even if an earlier availability value is still present.
The ``sitting-gate`` row follows that. With no agent runner above the shell the word is ``info``, and the person's commits, merges and pushes are not held.
Under a runner the same row names the seat, the ticket it sits on, the branches the push check covers, ``develop`` and ``main``, and the quorum.
A fresh tracker has no seat list, so that quorum is 2. When ``vissue.toml`` lists one active seat, that seat decides the push only when its single ballot is a go; ``revise``, ``reject``, ``block`` and ``hold`` do not settle the push, so it warns and runs.
A ``warn`` or ``no`` row names anything that still needs action. The summary counts those rows and does not call ljos ready while any remain. A ready line appears only when no row needs action. The config row is always printed. With nothing set it says the defaults apply. A missing ``ljos.toml`` is not a warning, because those defaults cover it. ``ljos doctor --fix`` writes that file when asked, and the file sets no keys. The next command is still ``ljos remember``. Add ``--all`` to see every row.
``ljos doctor --all`` also prints the optional ``git hooks`` row. When ``core.hooksPath`` is unset, that row ends with ``, so run `ljos git-hooks install`.`` It stays outside the short report and its action-row count.

Two sessions of one runner do not share a seat. With ``LJOS_SEAT`` unset, Claude Code, Codex and Cursor each take a name from the session id in this process, such as ``claude-k3j9x0a1b2``. An id that exists only on a parent does not count. Mail, claims and notes use that name, so one session can write to the other. Search and recall still read the whole runner: a lesson stored by one session is there for the next. Set ``LJOS_SEAT`` to a name of your own when the sessions should be one seat. ``ljos seat`` prints the name and where it came from. The how-to :doc:`Run two agents on one repository <howto-agents>` walks that case.

To install by hand, with ``cargo-binstall`` already on ``PATH``, or to see what onboarding would write:

.. code:: console

   $ cargo binstall --locked ljos packset deedar-cli claimdag-cli vissue-cli vissue-mcp ljos-policyd ljos-consensus
   $ ljos onboard --dry-run
   $ ljos onboard
   $ ljos doctor

``ljos onboard`` writes the MCP entry, the hooks and the skill into each runner it finds.
Its ticket row names the new tracker directory and the configuration file it wrote.
Its memory row says the writer started without printing its local address.
``ljos onboard --example`` lists the runners ljos knows.

Nothing else needs a variable set.
``ljos onboard`` makes a deed store, a tracker and a config file for ``vissue``.
Outside a temporary home, it also starts the memory writer.
Under a temporary home, memory is off unless ``PACKSET_URL`` names a pack or a writer port is set.

The runner runs a hook only after you trust it. Trust each ljos hook in the runner.
Trust it again after an upgrade rewrites one.

A lesson and a search
=====================

.. BEGIN ljos-sample tutorial-search

.. code:: console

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

.. END ljos-sample tutorial-search

The id and the review time are the ones that run printed. ``ljos show a6ae2751`` opens that memory. A ``local:`` id opens the same way. The name is the login name. This sample's login is ada.
That line is printed on the first write that had to pick a seat. A later write in the same place does not print it again. A conversation that already has a seat record writes as that seat and does not print the line.
Typed at a terminal, the search row says ``lesson, today``.
With no terminal, a script or cron as well as a runner, the same row says ``lesson, from an agent``.
A container, a CI runner, ``setsid``, or a parent process that carries a runner's variables is that same case: no login terminal was found, or a runner was detected. ``ljos remember`` still stores the lesson as an agent's, and it prints one sentence, ``stored from an agent because no terminal was found or a runner was detected; typing `ljos remember` in your own login terminal stores it as yours.`` The search row stays ``lesson, from an agent``. Run the same command from your own login terminal when the row should say ``lesson, today``. An agent is not treated as that person.

.. BEGIN ljos-sample tutorial-script

.. code:: console

   $ ljos remember "The lexical default is BM25+. It beat BM25 by two points on turns."
   ljos: no seat was named and this write uses ada, so run `export LJOS_SEAT=NAME`.
   remembered (lesson): The lexical default is BM25+. It beat BM25 by two points on
   turns.
     id a6ae2751, next review 2026-11-12 21:40 +00:00
   saved as a standing lesson; run `ljos search "QUERY"` to read it
   stored from an agent because no terminal was found or a runner was detected;
   typing `ljos remember` in your own login terminal stores it as yours.
   $ ljos search "lexical default"
   matched by words (encoder not installed), so read
   https://leidarljos.github.io/ljos/getting-started.html#install or run
   `ljos doctor`.
   shown 1 of 1.
   This seat's rows come first.

   lesson, from an agent, today
     The lexical default is BM25+. It beat BM25 by two points on turns.
     place 1, 2 of 2 checks, id a6ae2751

.. END ljos-sample tutorial-script

A preference stored at that terminal is ``preference, today``.
With no terminal, a script or cron as well as a runner, the preference row is ``preference, from an agent, not checked``.
Search matches words when the encoder is absent. ``ljos search fusing`` finds a preference that contains that word.
``ljos search "which fusion"`` shares no word with either sentence and prints ``Nothing matched "which fusion". Try a shorter query, such as: ljos search fusion``. A match-mode line is not printed.
When the encoder ranked the page and the tracker orders it, closer rows come first, and among equally close rows this seat's rows come first. ``--as-of``, ``--source-machine``, ``--source-seat`` and ``--import-id`` skip the tracker, so this seat's rows come first on those pages. An empty tracker, or one that cannot be read, keeps this seat's rows first. A word ranking gives this seat a small boost in the score. When the tracker orders that page, the line is ``The first row is the closest match.`` When the tracker does not order it, this seat's rows come first. On a meaning search of now at the default floor, another seat's row appears in these cases. It covers at least half the terms the score rule counts, rounded up, and it either names the subject or shares a topic word and is filed on the current ticket's project or a project the query names. The score rule counts a distinctive topic word, and it also counts ``test``, ``error``, a two-letter word such as ``uv``, ``pr``, ``ox``, or ``go``, and a version. A later row that shares only ``test`` and ``error``, only ``pr`` and ``ci``, or only ``0.13.8`` is left out before that half is read. Filing that row on the project does not put it back. A topic word is a word of 3 or more characters that is not a stop word. ``the``, ``test``, ``code``, ``error``, ``keep``, ``work``, and ``task`` are stop words. A version such as ``0.13.8`` splits into shorter pieces, so it is not a topic word. A word shorter than 3 characters is not a topic word. It keeps a row that is not the encoder's first hit only when the query spells it and it is an alias, as ``uv`` does at cosine 0.66. A version such as ``0.13.8`` does not. It shares a distinctive topic word at cosine 0.66 or more. It shares a shorter alias the query spells, such as ``uv`` or ``js``, at cosine 0.66 or more. A spelled ``go`` does not count as that alias. It is the encoder's first hit at cosine 0.66 or more and shares a query term such as ``0.13.8``, ``ox``, ``pr``, ``ci``, ``go``, ``test``, or ``error``. It shares only a weak topic word, such as ``file``, ``note``, or ``review``, with a query that also names a distinctive term, at cosine 0.80 or more. It shares no query word and is the encoder's first hit at cosine 0.80 or more, or it shares an alias at that cosine on any rank. On a query made only of weak words, this seat's covered topic-word row stays when its score clears the floor or its cosine is 0.66 or more. Another seat's covered topic-word row stays at cosine 0.66 or more. Under cosine 0.66 that covered row stays when its score clears the floor and it either names the subject or is filed on the current ticket's project or a project the query names. A spelled ``uv`` counts toward that half. An alias the query does not spell does not count toward that half. That alias still names the subject, so the row stays at cosine 0.80 or more. A word ranking keeps a half-coverage row without naming the subject.
The default line says whether the printed rows matched by meaning, words, or both. ``--explain`` names CombMNZ, MMR and FSRS.
0.66 is the line the prompt hook uses for a hit the encoder lists at the top. The default floor then needs 0.80 for another seat when no distinctive word is shared; this seat's own no-word row still stays at 0.66 when it is that first hit.
A weaker cross-seat hit does not fill a short list. At the default floor, another seat's row fills that list when it covers at least half the terms the score rule counts, rounded up, and it either names the subject or shares a topic word and is filed on the current ticket's project or a project the query names. A later row that shares only ``test`` and ``error``, only ``pr`` and ``ci``, or only ``0.13.8`` does not fill the list. Filing that row on the project does not put it back. When those were the only rows, the line is ``Nothing relevant was found.`` A match-mode line is not printed on that empty page.
A busy pack is asked again for ``LJOS_SEARCH_BUSY_WAIT`` seconds (2 when unset, ``0`` does not wait), following ``Retry-After`` or a JSON ``retry_ms``, and a writer that becomes free still ranks by meaning. When that wait runs out, search ranks by words, keeps a hit that names the subject, and prints one line on stderr, ``Memory is busy, so these results are ranked by words. If this persists, run `ljos doctor`.`` The fallback also runs when packsetd sheds the read, or when a warm ``/v1/search`` takes longer than ``LJOS_SEARCH_BUSY_WAIT`` or the 3 second warm budget, whichever is longer. A cold encoder, including one packsetd stopped while idle, gets ``LJOS_SEARCH_WAIT`` seconds on top of the warm budget. When that runs out, the line says ``Memory is warming up`` and not ``Memory is busy``. Set ``LJOS_SEARCH_BUSY_WAIT`` to a larger whole number of seconds to wait longer. ``PACKSET_EMBED_QUERY_WAIT_MS`` sets how long a search on packsetd waits for its embed encoder; that setting is in packset 0.20.0 and later. ``--explain`` names that wait when the search fell back as busy. A writer that has not opened, or is not running, gets the same line with ``starting`` or ``not running``. The words come from the listing a hook last kept on this machine and this seat's memory slot. That listing is the one kept for this seat, and a listing kept under a token is read only by a command that carries that token now. A row of another seat, or one whose source carries a credential, is left out. The files are kept with mode 0600 in a directory of mode 0700. A kept file is read only when it is a plain file of this user, with one name, that no other user can write, in a directory of this user that no other user can write, and a link is not followed. Each directory above that one, up to ``$HOME`` or from ``/`` when it is outside ``$HOME``, must be owned by this user or root and not writable by a group or another user unless it is sticky as ``/tmp`` is. A link on that way, a linked ``XDG_DATA_HOME`` among them, is followed only when this user or root owns it and the directories it leads through pass the same rule; otherwise the listing is neither read nor kept. A hook that finds that directory writable by a group or another user takes those bits off, and one that finds a link or another user's directory keeps nothing there. A hook reads its kept listing only when the file names this seat. A workspace name with a dot or a slash has a file of its own. The tracker's kept and attempt rows of another seat are not found, and a file there is read only when it is a plain file that not every user can write. A search, ``ljos show``, ``ljos forget`` and ``ljos memory integrate`` read the slot's index and kept rows, and forget and integrate its receipts and watermark, only when the file has one name and no directory from the slot down to it is a link, so a pipe or a link there is passed over at once. ``ljos recall`` and ``ljos sitting`` print the line once as well. When no words match on a busy writer, the command exits 1.

.. BEGIN ljos-sample tutorial-prefer

.. code:: console

   $ ljos prefer "CombMNZ over RRF for fusing two ballots."
   remembered (preference): CombMNZ over RRF for fusing two ballots.
     id f8b725a9, next review 2026-11-12 21:40 +00:00
   $ ljos search fusing
   matched by words (encoder not installed), so read
   https://leidarljos.github.io/ljos/getting-started.html#install or run
   `ljos doctor`.
   shown 1 of 1.
   This seat's rows come first.

   preference, today
     CombMNZ over RRF for fusing two ballots.
     place 1, 2 of 2 checks, id f8b725a9

.. END ljos-sample tutorial-prefer

``ljos due`` lists claims when their review time arrives. A claim you stop reviewing sinks in search.
The how-to :doc:`Keep memory current <howto-memory>` is the review clock, ``ljos graded`` and ``ljos forget``.

A ticket
========

.. code:: console

   $ LJOS_SEAT=alice ljos file "Pick a codec" -p demo -t decision --options keep,drop
   demo-2f5j
   project: demo
   demo-2f5j  TODO  [#C]  Pick a codec
   file: /home/you/.local/share/vissue/tracker/Software/demo/issues.org
   next: `ljos sitting demo-2f5j` starts work.

The id is the only line on standard output, so ``id=$(LJOS_SEAT=alice ljos file ...)`` captures it.
The heading, path and next command are on standard error. A commit that landed is not printed. ``ljos file --verbose`` prints it. A refusal is still printed. The id in the heading is the same one.
The ``file:`` line is the absolute path. ``/home/you`` above names the home directory.
Under a runner that already recorded a seat, ljos names both and writes as ``LJOS_SEAT``.
With no git identity the heading is still written, and the last line is ``The tracker commit was refused: Author identity unknown. Set it with `git config --global user.name "Your Name"` and `git config --global user.email "you@example.com"`, then run the command again.``
``ljos doctor`` then warns that the issue file is uncommitted.

The file is Org. ``vissue show demo-2f5j`` prints the heading, and the tracker repository is the one ``ljos doctor --all`` names under ``tracker``.
A sitting recorded for another tracker is not this ticket's parent. The line names that ticket and the new ticket is filed at the top of the project.
When a decision has no personas, the sitting names a complete example: ``ljos persona reviewer --anchor 0.5 --view "checks codec choices" --about codec``.

Open the day's work
===================

A plan files one parent and its checklist in a single tracker commit, claims the parent, and prints the items with their ids. The next unfinished item is the one to do. ``ljos finish`` on that id marks it done and names the one after it. ``ljos ready --mine`` names the same next item later, without opening the sitting again.

.. code:: console

   $ LJOS_SEAT=alice ljos sitting --plan "Ship the codec" -p day -- "measure the files" "pick a default" "write the note"
   day-ab12  Ship the codec
     day-cd34  measure the files
     day-ef56  pick a default
     day-gh78  write the note
   next: day-cd34  measure the files
   tracker: day-ab12 STARTED under alice
   matched by words (encoder not installed)
   day-ab12 is yours. `ljos finish day-ab12 --lesson "..."` closes the sitting; `ljos sitting day-ab12 --verbose` prints every section.
   $ LJOS_SEAT=alice ljos finish day-cd34
   finished day-cd34; your open sitting is day-ab12
   ticked day-cd34
   next: day-ef56  pick a default
   $ LJOS_SEAT=alice ljos ready --mine
   next: day-ef56  pick a default

``ljos ready`` without ``--mine`` prints the first 20 open tickets, headed ``ready  shown X of Y``, and ends a truncated page with a hint naming ``--limit``, ``--all``, ``-p``, ``--unclaimed`` and ``--mine``. It omits the hint when every ticket fits.
This seat's claims come first, then unclaimed work by priority and recent activity, then other seats' claims, with long-stale claims last.
``ljos claim`` with no id claims the first ready ticket in ``ljos ready`` order that no other seat holds, and the first claim creates the claim graph. After ``ljos file "Pick a codec" -p demo``, that claim takes the ticket just filed. A seat that already holds a ready ticket is refused, and the refusal names how to finish or release it. When no ticket is left, the line is ``claim: no ticket is ready on this seat, so file one with `ljos file "TITLE" -p PROJECT` ``.
``--all`` prints every ticket, and ``--limit N`` prints N.

``ljos list`` and ``ljos ls`` are the same command. They take the same flags, including ``-p PROJECT``, and print the same page.

To work one ticket with no plan, run ``ljos sitting ID``.
It claims the ticket and prints what the seat remembers about it.
When the pack answers but nothing matches, it prints ``No matching memories for this task.`` instead of leaving that part blank.
``ljos note "TEXT"`` writes on that ticket, and ``ljos finish`` with no id ends the sitting of a ticket this sitting claimed, other than a checklist heading. A ``checklist`` heading with no recorded signoff step is ticked done, and the claim on its parent stays. A recorded signoff step stays TODO until its checks pass. A ticket that is not a checklist heading closes via ``ljos finish ID --close`` (or MCP ``ljos_finish`` with ``close: true``) after its checks pass. Regular work needs a verified deed. A single holder may close when consensus falls short. That close gets ``double_check``. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close.
For regular work, finish open children and cite a deed that passes ``deedar evidence``. To cancel, use ``--status cancelled --close`` when no child is open and ballots are not split.
When a required deed or consensus is missing, the refusal names ``deedar create`` and ``ljos deed`` or ``ljos vote`` and ``ljos consensus``, and writes nothing.
A plain ``ljos finish`` has ended the sitting, so close that ticket by its id with ``ljos finish ID --close``.
``ljos finish --close`` with no id and no open sitting says so and names that form.
While a sitting is open, ``ljos file`` files the new ticket under it, and ``--top`` files it at the top of the project.
While a non-plan sitting is open, ``ljos ready --mine`` names its ticket and says it ``has no plan items``.
After plain ``ljos finish`` ends that sitting, ``ljos ready --mine`` prints ``no unfinished item``.

The ids are the ones that run printed. The parent is claimed. Each item stays open until ``ljos finish`` ticks it. A sitting with no ``--verbose`` prints the claim, one line for claims still held, what the seat remembers, and the close. With ``--no-embed`` the pack has no encoder, so the sitting prints ``matched by words (encoder not installed)``. Quiet claims are ``N quiet claims are still yours (ljos release --stale)``. Claims untouched for longer than ``LJOS_STALE_DAYS`` (7) are one line, ``ljos claims --stale``. ``ljos sitting ISSUE --verbose`` prints every section.
Under a runner the holder on the ``STARTED`` line can be ``alice`` plus ``@`` and a session tag. The claim command below prints the seat name.

A second seat
=============

One seat holds a ticket at a time. Bob's claim is refused, and the refusal names alice:

.. code:: console

   $ LJOS_SEAT=alice ljos claim demo-2f5j --assignee alice
   gen=2
   tracker: demo-2f5j STARTED under alice
   tracker git: committed chore(issues): demo-2f5j claimed by alice; no remote, kept local
   $ LJOS_SEAT=bob ljos claim demo-2f5j --assignee bob
   claim: demo-2f5j is held by another (alice, seat alice, still running, since TIME), not by bob, so run `ljos send alice TEXT`.

The line goes to stderr and the exit status is 1. It names ``ljos send``. TIME is when alice claimed it. The ticket stays with alice.
The same refusal over ``ljos mcp`` starts with ``label claim-conflict:``.
Bob can file another ticket. To help on this one, bob writes a note.

.. BEGIN ljos-sample tutorial-timeline

.. code:: console

   $ LJOS_SEAT=alice ljos note demo-2f5j "the codec is one file"
   demo-2f5j: noted
   $ ljos timeline demo-2f5j
   timeline of demo-2f5j: Pick a codec
   events  shown 4 of 4, oldest first

   2026-11-12, today, tracker
     created

   2026-11-12 21:40, today, same day, tracker
     claimed by alice

   2026-11-12 21:40, today, same day, tracker
     TODO -> STARTED

   2026-11-12 21:40, today, same day, tracker
     note: [unverified 0123456789abcdef] the codec is one file
     | [end 0123456789abcdef]

.. END ljos-sample tutorial-timeline

``ljos timeline`` prints the ticket's rows oldest first.
The note is one row: ``note: [unverified HASH]`` the text ``[end HASH]``. The hash is the fence. The text inside is tracker text from the ticket.
A row that does not fit wraps. The next line starts with ``|`` and keeps ``[end HASH]`` whole.
``vissue show demo-2f5j`` prints the heading and the log, newest first, including the note. ``ljos recall`` prints the issue as unverified tracker text. The note is on the timeline, not in that text.
``ljos digest`` reads the tracker and says what each seat filed, claimed and voted on.

Both seats can vote. From one shell each name counts, and ``ljos consensus`` names both ballots:

..
   # proseguard:off
.. code:: console

   $ LJOS_SEAT=alice ljos vote demo-2f5j --for keep --used none
   demo-2f5j: alice voted keep
   demo-2f5j: 1 vote from 1 option
     keep                     1 (alice)
     one ballot only: keep, which nobody has agreed with yet
   recorded on the tracker: alice for keep on demo-2f5j
   ballot signed by alice with key … session alice
   alice cast by alice, parent alice
   tracker git: committed chore(issues): demo-2f5j ballot cast by alice; no remote, kept local
   $ LJOS_SEAT=bob ljos vote demo-2f5j --for keep --used none
   demo-2f5j: bob voted keep
   demo-2f5j: 2 votes from 1 option
     keep                     2 (alice, bob)
     unanimous: keep (2 of 2); `vissue consensus demo-2f5j` weighs it
   recorded on the tracker: bob for keep on demo-2f5j
   ballot signed by bob with key … session alice
   claimed session bob, same shell as alice
   bob cast by bob, parent alice
   tracker git: committed chore(issues): demo-2f5j ballot cast by bob; no remote, kept local
   $ LJOS_SEAT=alice ljos consensus demo-2f5j --no-file
   verdict: the ballots pick keep, and that clears a push onto `develop` or `main`.
   push cite: demo-2f5j decides keep for a push by alice; counted alice for keep, bob for keep
   protected push: demo-2f5j has a settled consensus for a push onto `develop` or `main`
   provenance:
     alice cast by alice, parent alice
     bob cast by bob, parent alice
   shared parent alice: alice, bob
   advice, which does not decide a push: the weighted settle over every ballot
   demo-2f5j: 2 ballots over 1 option, trust default (equal weight)
     count
       keep                     2 (alice, bob)
     consensus after 0 round(s)
       keep                     1.000
     social power
       alice                    0.500
       bob                      0.500
     holds: keep (1.000 of the group's weight)

..
   # proseguard:on

The first line is the verdict: which option the ballots pick, and whether that clears a push onto ``develop`` or ``main``. ``push cite`` and ``protected push`` are the same checks in full.
From one shell the two names both count, and those two clear the protected-branch check.
The lines under ``advice`` are the weighted settle.
They count every recorded ballot. The verdict counts every named ballot, a persona ballot included.
The advice does not replace that count.
``social power`` names each seat's weight. ``holds`` names the option and its share of the group's weight.
A signature line and ``tracker git:`` follow each vote. A later ballot by the same name replaces the earlier one.
The how-to :doc:`Vote and settle a decision <howto-vote>` is that case, and ``ljos learn``.
The docs of beads, Mem0, Letta, Zep, Basic Memory and git-bug, read on 2026-11-10, describe no vote. The comparison is :doc:`How ljos compares <compare>`.

Take it off
===========

.. BEGIN ljos-sample offboard

.. END ljos-sample offboard

``ljos offboard`` removes the ljos entries from each runner's files and leaves the rest of each file as it was.
With no runner onboarded it prints ``ok``, ``offboard``, ``nothing installed by ljos onboard``.

.. BEGIN ljos-sample uninstall

.. END ljos-sample uninstall

``ljos uninstall --dry-run`` names each step and takes none. Without the flag, ``ljos uninstall`` takes them:
every runner is offboarded, the global git hooks go back,
the ljos programs are removed, and a stub named ``ljos`` stays behind to answer every hook
with an allow until each running agent session restarts. packset, vissue, deedar and claimdag stay.
The memory writer keeps running until ``packset stop``. ``ljos uninstall --all`` removes the seat programs.
With the binary already gone,
``curl -fsSLO https://github.com/leidarljos/ljos/releases/latest/download/uninstall.sh && sh uninstall.sh``
does the same.

Where next
==========

- :doc:`How-to guides <howto>`: one task a page. Runners, two agents on one repository, the review clock, a sitting, mail, a signed handover, votes, and the command check.
- :doc:`Run two agents on one repository <howto-agents>`: the seat each session gets, mail between them, and how they split the tickets.
- :doc:`Reference <reference>`: every verb, the MCP tools, the hooks and the variables.
- :doc:`Explanation <explanation>`: why the stores are split the way they are.
- :doc:`How ljos compares <compare>`: the tables behind the comparisons above.
