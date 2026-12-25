.. [[[cog import ljos_version as v; v.lines("", ":description: This page describes ljos {version}.", ":cover: https://leidarljos.github.io/ljos/_static/og.png", "", "This page describes ljos {version}.", "")]]]

:description: This page describes ljos 1.4.0.
:cover: https://leidarljos.github.io/ljos/_static/og.png

This page describes ljos 1.4.0.

.. [[[end]]]

One seat over the habitats
==========================

|image1|

ljos keeps nothing of its own. Each kind of fact lives in one store. ljos calls that
store's command line to read or write it.

The aim is plain. Several agents work on one project, and they should reach agreement and
work things out between them. They need a place to say what the work is, who holds it, and
what each of them thinks. They also need something underneath that stops a dangerous command
before it runs. The first is the seat. The second is ``ljos-policyd``.

====================== ======================================================== ============================================== ============================= ==================================================== ===========================
Store                  Keeps                                                    Lives                                          Lasts                         Written by                                           Look at it
====================== ======================================================== ============================================== ============================= ==================================================== ===========================
tracker (vissue)       tickets, notes, votes, the deeds a ticket cites          org files in a git repository                  as long as the repository     ``ljos file``, ``note``, ``vote``, ``finish``        ``vissue show ID``
pack (packset)         memories: lessons, preferences, personas, trust          the ``packsetd`` daemon's store                until superseded or forgotten ``ljos remember``, ``prefer``, ``accept``, ``learn`` ``ljos search WORDS``
deed store (deedar)    signed records of what a piece of work produced          a content-addressed directory                  permanent                     ``deedar create``                                    ``ljos evidence ACCESSION``
claim graph (claimdag) who is working on what right now, as a lease per sitting ``$XDG_RUNTIME_DIR/claimdag``, one per machine until reboot                  ``ljos sitting``, ``finish``, ``release``            ``claimdag list --all``
consensus              the weighting that settles a vote                        computed from the tracker and the pack         nothing stored                ``ljos consensus``                                   ``ljos consensus ID``
====================== ======================================================== ============================================== ============================= ==================================================== ===========================

``ljos search`` reads the pack and the tracker. A ticket is included when its title, body or notes cover the query. A title that shares only one common word with a longer query is left out. A distinctive word, or two shared words, still matches. The notes band needs every query term in one body, one logbook entry, or one drawer, or in the title plus that unit. Words scattered across separate notes are not a notes match. A notes-band ticket from another seat ranks behind this seat's rows and behind a memory or a title match. An exact or near title leads and is ordered by project only, while the encoder is loading and after it has answered, so the equal-coverage keys apply to every other row. The row names the ticket id and the title, so ``ljos recall ID`` opens it. A search that found nothing prints no match-mode line. The line is ``Nothing matched "which fusion". Try a shorter query, such as: ljos search fusion``.

The claim graph shows itself least, by design. It answers one question while work runs: is
anyone already on this ticket, here, now? ``ljos sitting`` takes the ticket's node before the command
returns. A second sitting on the same ticket learns who has the ticket. ``ljos finish`` ticks a ``checklist`` heading with no recorded signoff step done, and the claim on its parent stays. A recorded signoff step stays TODO until its checks pass. A ticket that is not a checklist heading closes via ``ljos finish ID --close`` (or MCP ``ljos_finish`` with ``close: true``) after its checks pass. Regular work needs a verified deed. A single holder may close when consensus falls short. That close gets ``double_check``. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close. With ``--close`` on a ticket that is not a checklist heading and a status of ``done`` or ``cancelled``, that close completes
the node and closes the ticket. With ``failed`` on a ticket that is not a checklist heading, ``--close`` still hands the node back. A reboot clears the store, and a lease never outlives its holder.

A deed accession is the one identifier the writable stores share. The tracker cites it on a
ticket, and the pack cites it in a memory. The deed store answers for it.

The contracts
=============

- Citing a deed names it. The bytes stay in deedar.
- A finish of a ticket this sitting claimed, other than a checklist heading, ends the sitting. A ``checklist`` heading with no recorded signoff step is ticked done, and the claim on its parent stays. Close the ticket with ``ljos finish ID --close`` (or ``ljos_finish`` with ``close: true``) after its checks pass. Regular work needs a verified deed. A single holder may close when consensus falls short. That close gets ``double_check``. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close.
- A plain finish ticks a ``checklist`` heading with no recorded signoff step done, and the claim on its parent stays. A recorded signoff step stays TODO until its checks pass. A ticket that is not a checklist heading stays open until closed after its checks pass via ``ljos finish ID --close`` or ``ljos_finish`` with ``close: true``.
- Cards are read-only. The seat writes to the pack, and a person writes the cards.
- A tool that fails is a store refusing or down, and it says which. It is never an empty answer.
- ljos calls no model, unless the person turns on Jev.

How a shell command is judged
=============================

Before an agent's shell command runs, the runner's hook hands it to ``ljos hook``. ``ljos hook``
asks ``ljos-policyd`` and relays the answer. policyd is the one place that says whether a
command is dangerous. It is the trusted part. ljos is not. By default neither stops the
command: the answer is a label and a warning line, and the command runs.
``block-on-warning`` does not block. It warns with the rule's label.
A cloud seat's push rule, below, is the one exception.

An earlier ljos ran nine checks of its own before it asked policyd. Each check came from a
real incident, and each one refused work it should not have. A parser cannot stop a hostile
process of the same user, and it can refuse a harmless command. So 0.35.0 drops those checks.
Two remain, because only ljos knows the tracker and the sitting. They are described below.

Three answers
-------------

policyd answers allow, warn or rewrite. A warning names the rule and says why, and the runner
shows it as one line while the command runs. An older policyd that answers deny or prompt reads as
the same warning. A policyd config that sets ``block-on-warning`` does not block. ljos warns with the rule's label.
The command runs. A refusal that stalls a turn costs more than the mistake it stops, and a
warning still reaches the person. It is also the only thing between a runner and the command,
so keep backups and protect branches on the forge.

It reads the command as a shell does. It looks through ``sh -c``, ``env``, ``timeout``, ``xargs`` and
``nohup``. It follows ``$cmd``, pipes and quotes. It does not run a shell, and it does not read the
scripts a command runs.

The built-in law covers:

- privilege: ``sudo``, and ``chmod`` that sets setuid
- code from the network: ``curl`` or ``wget`` piped to a shell, and decoded text piped to a shell
- raw disks: writes with ``dd of=/dev/...``, ``mkfs`` and ``wipefs``
- deletes: ``rm -rf`` outside the work tree and ``/tmp``, and recursive ``chmod`` or ``chown`` on system trees
- shared history: a force push to ``main``, ``master``, ``develop`` or a protected branch
- published refs: deleting a remote branch, ``git filter-branch``, ``git filter-repo``, ``git reflog expire``, and deleting a published ref
- uncommitted work: ``git reset --hard``, ``git clean -fd``, ``git checkout .`` and ``git stash clear``, as one warning
- credentials: reading a named credential file, or sending one over the network
- its own rules: writes to the hook files, the policy files and the ljos programs
- mail: outbound mail whose From is not the person's own address

An ordinary push of a branch runs.
A lease push or a force push runs too, with one ``allow\twarn\tgit-force-push\t...`` line, and the bypass log keeps the label.
A recursive delete outside ``/tmp`` runs the same way under ``rm-rf-outside-tmp``, and a write to the hook files, the policy files or the ljos programs under ``writes-seat-file``.

Pushing with a credential
-------------------------

policyd warns on a token on the command line. A remote URL that carries a token is that same
line, so the warning is the same. The line is kept in shell history, and the token is visible
in the process list.

Push with a credential through GIT_ASKPASS or a git credential helper, never with a token in the URL or argv.

``GIT_ASKPASS`` names a program. Git runs that program and reads the password from its standard
output. The program prints the token alone. Git passes its prompt as the program's only
argument. ``/path/to/askpass`` and ``REF`` are placeholders.

.. code:: console

   $ GIT_ASKPASS=/path/to/askpass git push origin REF

A git credential helper is a program git runs when it needs a password. Git passes the
argument ``get``. The helper prints two lines. The first line is ``username=USER``. The second line
is ``password=`` with the token immediately after the equals sign. The helper reads the token
from a file. The git command names the helper. ``/path/to/helper``, ``USER`` and ``REF`` are placeholders.

.. code:: console

   $ git -c credential.helper=/path/to/helper push origin REF

The rewrite
-----------

Some commands are not dangerous. They are wrong for this project. A warning
on them costs a round trip, and the agent often runs the same line again.

So policyd can answer with the fixed command. The answer is one line: ``allow``, then ``rewrite``, then
the new command, separated by tabs. Its first rewrite runs the command through ``uv run``.

The new command runs only when the guard has no warning on it. The terminal harness, the command harness, the build harness and
the editor harness's ``preToolUse`` accept an updated command from the hook, and ljos hands the new line back
through that field. A runner without that field runs the old line, with a warning that names the
new command. policyd writes a log of what it warns on.

Each swap also shows a note naming both commands and keeps a row in
``$XDG_DATA_HOME/ljos/rewrite.jsonl``. A repository's ``rewrite = false`` runs its lines as written.

The two checks ljos keeps
-------------------------

- The tracker is written through ljos. A command, or a file tool, that writes the tracker's
  files by hand gets a warning. Ticket text is data, so a ticket body that mentions a path or a
  command is never read as one.
- Under a runner, ``judge_line`` labels a hold-record write.
  It also labels a protected-branch push while the ticket still awaits a settled consensus.
  The labeled command runs.
  ``git commit``, ``merge``, ``rebase``, ``cherry-pick``, ``revert``, ``am``, ``pull``, and a topic ``push`` stay outside that label.
  One active seat settles a protected push only on a go.
  ``revise``, ``reject``, ``block`` and ``hold`` leave that push unsettled.
  With two or more names, or an empty roster, the push warns until the names reach a settled consensus.
  The default ``quorum`` is 2.
  A user or seat layer can set another number.
  A repository layer can raise it.
  ``pre-push`` returns an error when the ref list or a commit cannot be read.
  ``git push`` aborts when that hook exits non-zero.

What fails open
---------------

If ``ljos-policyd`` is missing, slow or crashes, the command runs and ljos logs a warning.
Stopping every tool call because a checker was busy cost more than it saved. ``ljos doctor``
shows the policy row, which says whether policyd runs its own table or phronesis after that table. ``ljos policy -- COMMAND`` prints the answer for one command without running it.

What policyd is not
-------------------

policyd reads tool calls. It is not a sandbox. Code that runs as the same user, outside a tool
call, can write what policyd warns on, and a warned command still runs. The
files it guards are safer if they are owned by root. Treat it as a way to flag an agent's
mistake, and use the operating system to stop an attacker.

Cloud seats
-----------

A cloud seat has one push rule. It may push the branches named in its ``ljos.toml`` and ``develop``.
It may not force a push or delete a ref. Opening or merging a pull request is not refused.
Branch protection on the remote does the rest.

Who is sitting
==============

The seat is the name an agent works under. ``LJOS_SEAT`` sets it, and so does a ``seat=`` line
in ``~/.config/ljos/env`` or a row in ``~/.config/ljos/seats.toml``. ``ljos-mcp`` does not take
the seat from the client that connected. A read with none of those set looks at every seat.
A write uses the login name, or a short stable name when that login is missing, and the first such write says to set ``LJOS_SEAT``.
An MCP write on a shared server needs the ``seat`` argument when that session has no stamped seat of its own.
The call is refused in one line, and the write is not stored under a guessed seat. A read still runs.
``ljos seat`` prints the seat, the holder, and where each name came from. When that source is the most recent write on this machine, it names ``export LJOS_SEAT=NAME``.

With ``LJOS_SEAT`` unset, a session of Claude Code, Codex or Cursor sits as the runner's name plus a short id of the session id in this process. An id that exists only on a parent does not count.
Mail, claims and notes use that name, so two sessions can tell each other apart.
Search and recall use the runner's name as the family, so a lesson is not split across that runner's sessions.
An exported ``LJOS_SEAT`` is the seat for every session that carries it.
The holder is ``SEAT@session``, and the session id is the one the runner gives.

On a fresh tracker with no seat list, any seat may write. An unset seat with no conversation
record writes as the login name, or as a short stable name when that login is missing, and the first write says so. A conversation that already has a
seat record writes as that seat. Once the tracker's ``vissue.toml`` lists seats, a tracker write
from a seat it does not list is refused.

- ``ljos seat add NAME`` writes the seat's row in ``vissue.toml``.
- Solo mode: when ``vissue.toml`` lists one active seat, that seat settles a protected push only on a go.
  ``revise``, ``reject``, ``block`` and ``hold`` leave that push unsettled.
  With two or more names, or an empty roster, the push warns until the names reach a settled consensus.
  The default ``quorum`` is 2.
  A user or seat layer can set another number.
  A repository layer can raise it.
- A grant with ``push=own`` lets one named seat push protected branches on tickets it filed or has claimed; legacy ``close=`` rows remain parseable.
- A ``checklist`` heading with no recorded signoff step is ticked done. A recorded signoff step stays TODO until its checks pass. A ticket that is not a checklist heading closes via ``ljos finish ID --close`` (or ``ljos_finish`` with ``close: true``) after its checks pass. Regular work needs a verified deed. A single holder may close when consensus falls short. That close gets ``double_check``. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close.

A push grant is made with ``ljos seat grant SEAT push=own --quote "..." --at ISO --via RECORDER``. The
row lives in ``vissue.toml``. It holds the quote, the time, the recorder and the tracker commit. A
grant edited in by hand is ignored, because only the command writes the commit that backs the row.
A seat cannot grant itself ``push=own``. A seat may record a named-ticket push grant for itself. Every push that uses the grant cites the record, so that push can be
traced to the words that allowed it.

A shell-only agent has no MCP client and no hook. ``ljos onboard`` for such a runner writes the skill
and an env file. Source the file, and ``LJOS_SEAT`` is the name.

Nothing else needs a variable.
``ljos onboard`` makes the deed store and the tracker.
Outside a temporary home, it also starts the pack writer.
Under a temporary home, memory is off unless ``PACKSET_URL`` names a pack or a writer port is set.
``ljos offboard`` removes what onboard wrote.

What happened
=============

Several seats write to one tracker, so the question "what happened while I was away" needs
one answer. Today it takes several: ``ljos timeline ID``, ``ljos claims`` and ``ljos log --seat NAME``.
``ljos digest`` reads the tracker and reports, for each seat, what it
filed, claimed, voted on, noted and finished. It writes nothing.

Agreement that learns
=====================

A tally counts, and a count is right only when every voter is worth the same. The seat settles a
vote with DeGroot's model (doi:10.1080/01621459.1974.10480137). Friedkin and Johnsen's anchored
version (doi:10.1080/0022250X.1990.9990069) is the other option. Both run over trust rows. The
rows are pack atoms, so they are dated, they can be replaced, and they export.

``ljos learn`` moves the rows by what turned out right. Each voter has a record of outcomes that
agreed with its ballot and outcomes that did not. The rows are the log odds of that record. A
voter is weighed by what it got right, not by how often it was punished.

The multiplicative update of Hedge (doi:10.1006/jcss.1997.1504) is kept as ``--rule hedge``. On
the consensus crate's synthetic voters, the record rule answered 0.929 of the questions. Hedge
answered 0.831, and a plain count answered 0.820. The crate has the setup: nine voters, four
hundred questions, twenty seeds.

When nobody names an outcome, ``ljos calibrate`` estimates each voter's accuracy from the project's
history (Dawid and Skene, doi:10.2307/2346806). It needs no truth labels.

Agents that run on one model share its mistakes. ``learn`` keeps the option each ticket closed on.
After five tickets have one, ``ljos consensus`` asks which voters err together and discounts them.
A short record also misleads, so ``learn`` shrinks each accuracy toward the panel's pooled accuracy
(Efron and Morris, doi:10.1080/01621459.1975.10479864).

A persona is a voter with a view, an anchor and the domains it speaks to. A panel seats the
personas whose domains the ticket speaks to. Each persona casts its own ballot before it reads
the others. Chen et al. (doi:10.48550/arXiv.2403.02419) show that a count does not improve with more
voices on hard items. A weighted settle is the alternative this seat takes.

A persona ballot and a Jev ballot count in the verdict and toward a protected push.

Jev
===

Jev is TypeSafe's decision model. It is the one place a model enters the seat, and it is optional.
It stays off unless ``~/.config/ljos/jev.toml`` says ``enabled = true``. A call sends the prompt and up
to ten candidate memories off the machine, so the machine has to allow that.

Jev does not judge commands. policyd does. Jev answers four kinds of question that have a local
answer already:

====== ====================================================================== =============================================================
Point  The question                                                           The local answer
====== ====================================================================== =============================================================
prompt which memories bear on this prompt, and is it a correction or a choice the encoder's cosine or a lexical match, and two phrase lists
ballot which option does a persona vote for, and what will the others pick    one subagent per persona
stop   has the agent claimed done beside a failing test                       rules on the held ticket
review is a memory that is due still true                                     the person grades it
====== ====================================================================== =============================================================

Jev answers with a probability and writes no text. So it replaces the answer at each point and
leaves the structure alone. If Jev does not answer, the local answer stands. A machine without
``jev.toml`` runs as before.

A ballot Jev casts is recorded as ``judge:MODEL``, not as the persona. The probability of the chosen
option is its confidence. ``learn`` updates the trust row of that judge, so Jev's calibration on
this seat's questions becomes a measurement. ``ljos judge-score`` reads the log.

Personas on one model are one voter. So a panel through Jev casts one ballot when every seat is
sure and all agree. A split or unsure panel goes to subagents, and the paid model is used only for
the contested question. That is a cascade in the sense of FrugalGPT (doi:10.48550/arXiv.2305.05176).

Every answer goes to ``jev-log.jsonl`` with the claim ids, a hash of the prompt and the latency. The
log does not keep the prompt. Nothing here trains on Jev's answers.

Memory that grows, is reviewed, decays, and is retracted
========================================================

|image2|

A claim enters the pack because someone said to keep it. It enters a review clock at the same
moment. The clock is the spaced-repetition model that the Free Spaced Repetition Scheduler fits to
review data (doi:10.1145/3534678.3539081). It tracks a stability in days, a difficulty and a due
date. A recalled claim grows more stable, and a lapsed claim halves. ``ljos due`` lists what the
seat is about to forget.

When the pack's decay slot is on, retrievability scales a search score, so an unreviewed claim
sinks without vanishing. On a corpus where one claim per topic stays recalled, retrievability ranks
the kept claim first 0.947 of the time. Lexical scoring is at chance, and a recency half-life gets
0.270. The packset site carries the table.

Many seats share one pack. Closer rows come first when the tracker orders the page, and among equally close rows this seat's rows come first. ``--as-of``, ``--source-machine``, ``--source-seat`` and ``--import-id`` skip the tracker, so this seat's rows come first on those pages. An empty tracker, or one that cannot be read, keeps this seat's rows first.
On a meaning search of now at the default floor, another seat's row appears in these cases. It covers at least half the terms the score rule counts, rounded up, and it either names the subject or shares a topic word and is filed on the current ticket's project or a project the query names. The score rule counts a distinctive topic word, and it also counts ``test``, ``error``, a two-letter word such as ``uv``, ``pr``, ``ox``, or ``go``, and a version. A later row that shares only ``test`` and ``error``, only ``pr`` and ``ci``, or only ``0.13.8`` is left out before that half is read. Filing that row on the project does not put it back. A topic word is a word of 3 or more characters that is not a stop word. ``the``, ``test``, ``code``, ``error``, ``keep``, ``work``, and ``task`` are stop words. A version such as ``0.13.8`` splits into shorter pieces, so it is not a topic word. A word shorter than 3 characters is not a topic word. It keeps a row that is not the encoder's first hit only when the query spells it and it is an alias, as ``uv`` does at cosine 0.66. A version such as ``0.13.8`` does not. It shares a distinctive topic word at cosine 0.66 or more. It shares a shorter alias the query spells, such as ``uv`` or ``js``, at cosine 0.66 or more. A spelled ``go`` does not count as that alias. It is the encoder's first hit at cosine 0.66 or more and shares a query term such as ``0.13.8``, ``ox``, ``pr``, ``ci``, ``go``, ``test``, or ``error``. It shares only a weak topic word, such as ``file``, ``note``, or ``review``, with a query that also names a distinctive term, at cosine 0.80 or more. It shares no query word and is the encoder's first hit at cosine 0.80 or more, or it shares an alias at that cosine on any rank. On a query made only of weak words, this seat's covered topic-word row stays when its score clears the floor or its cosine is 0.66 or more. Another seat's covered topic-word row stays at cosine 0.66 or more. Under cosine 0.66 that covered row stays when its score clears the floor and it either names the subject or is filed on the current ticket's project or a project the query names. A spelled ``uv`` counts toward that half. An alias the query does not spell does not count toward that half. That alias still names the subject, so the row stays at cosine 0.80 or more. A word ranking keeps a half-coverage row without naming the subject. Naming the subject is a lexical
score of at least 0.5. Packset sends that cosine apart from the fused score so a
client can set a floor on it. 0.66 is the line already used when the
encoder lists a hit at the top and the hit shares no word with the query: on
that measured set, an unrelated prompt's best cosine stayed at 0.653.
The default floor then needs 0.80 for another seat when no distinctive word is shared; this seat's own no-word row still stays at 0.66 when it is that first hit.
``drop_weak_cross_seat`` is that 0.66 line on a search of now.
A cross-seat row under the line does not fill a short list. At the default floor, another seat's row fills it when it covers at least half the terms the score rule counts, rounded up, and it either names the subject or shares a topic word and is filed on the current ticket's project or a project the query names. A later row that shares only ``test`` and ``error``, only ``pr`` and ``ci``, or only ``0.13.8`` does not fill the list. Filing that row on the project does not put it back. A spelled ``uv`` counts toward that half. An alias the query does not spell does not count toward that half. That alias still names the subject, so the row stays at cosine 0.80 or more. When those
were the only rows, the command prints ``Nothing relevant was found.`` No match-mode line is printed on that empty page.
``ljos search`` also reads the tracker. A ticket is included when its title, body or notes cover the query. A title that shares only one common word with a longer query is left out. A distinctive word, or two shared words, still matches. The notes band needs every query term in one body, one logbook entry, or one drawer, or in the title plus that unit. Words scattered across separate notes are not a notes match. A notes-band ticket from another seat ranks behind this seat's rows and behind a memory or a title match. An exact or near title leads and is ordered by project only, while the encoder is loading and after it has answered, so the equal-coverage keys apply to every other row. When the tracker orders the page, every other row is ordered by coverage, the sum of page-local ``word_rank::idf`` of the query terms the row covers. On equal coverage, this seat's rows come first, then a newer filing, claim, or note from this seat, then a nearer project, then the earlier order. A ticket this seat filed, claimed, or noted, whose title, body or notes cover two query terms, is added to the page. A ticket with no seat tag is not this seat's, unless the tracker roster names only this seat. The row names the ticket id and the title, so ``ljos recall ID`` opens it.
A search the pack answered with nothing prints no match-mode line. The line is ``Nothing matched "which fusion". Try a shorter query, such as: ljos search fusion``. When the
pack is busy, search ranks by words. Cosine is not required then, and a
hit that names the subject still answers.

A claim shown wrong is retracted with the deed that showed it. A contrary claim closes the old
claim's window. The record that it was held stays.

What writes the pack
--------------------

``remember``, ``prefer``, ``trust``, ``learn``, ``graded``, ``forget``, an imported handover, and a session-end
read when the conversation has an open sitting. At ``SessionEnd``, the hook keeps up to five sentences
that carry a cue word, from the person's and the agent's prose. It writes each as an unverified note
on that sitting's ticket. With no sitting, nothing goes to the pack or the tracker: the sentences
stay on this machine as notes that name no ticket, under ``.ljos/memory/kept`` beside the tracker.
The prompt hook never injects those notes, from either place, and ``ljos search`` leaves them out.
``LJOS_EXTRACT=off`` turns the read off.

A lesson an agent writes at ``finish`` is stored at once, labelled agent-derived at L0, and
``ljos accept`` marks it reviewed. A standing choice the person states in a
prompt is saved as a preference in their words. "From now on use bun, never yarn" is one.

When the seat speaks
--------------------

The hook speaks at a prompt, after a failed tool and at a stop. It fires its memories before a
compaction. A prompt gets what it activates, three claims at most. A claim reaches a session once
between compactions. It arrives when it first matters, not on every command after.

A runner that reports a failed tool gets a search of its own on the command and its error. A
compaction drops what the seat handed over, so the next delivery names the open ticket and where its
working set is.

Islands
-------

|image3|

A task does not touch everything a seat knows. The pack links each claim to the claims it shares
names with. ``ljos island`` finds the cluster a task activates. The top search hits are the seeds,
activation spreads two hops along the links, and the cluster comes back strongest first. That is
spreading activation over a semantic network (Collins and Loftus, doi:10.1037/0033-295X.82.6.407).

When the seat goes on to use an island, ``ljos island --fire`` says so. The strongest eight fire
together, and the weight of each link between them grows. Links nobody walks fade without being
deleted. That is Hebb's rule with Oja's forgetting term (doi:10.1007/BF00275687).

The island lost as a ranking on LongMemEval_S. The fused arm on that run
encodes with e5-large-v2. Activation flows to well-connected claims, and a
question asks for something else. So the island is what the seat prints beside the hits for
orientation, and what fires together after use. It is never the order the hits come in.

``longmemeval_s_recall`` scored the public cleaned LongMemEval_S file on one CPU.
From a checkout, invoke it as ``cargo run --release -p longmemeval_s_recall``.
Read the program at ``scripts/longmemeval_s_recall``.
The program keeps a download only after the pinned sha256 matches.
A hit needs one evidence session inside the cutoff.
Recall averages how much of the evidence set those same rows recovered.
One, five and ten are the depths the log prints.
Abstentions end in ``_abs`` and stay unscored.
Scoring 470 questions took 71.881 seconds.
The host was an Intel Xeon processor with 8 cores and MemTotal 49342768 kB.
The log names ``packset_core 0.17.0`` and ljos commit 6fac806b5ab91106bdbbdf24429a191d5371f349.
The two arm lines from eval.log follow.

.. code:: text

   arm bm25+ hit@1 0.848936 recall@1 0.549574 hit@5 0.959574 recall@5 0.909113 hit@10 0.982979 recall@10 0.949894
   arm island hit@1 0.848936 recall@1 0.549574 hit@5 0.959574 recall@5 0.909113 hit@10 0.959574 recall@10 0.909113

The arms agree at one and at five.
Activation leaves an untouched session unranked, so the island trails at ten.
This run loads no encoder, and neither a dense arm nor a fused arm appears.

Time as data
------------

Every record is dated. An atom carries the writer's clock and the window it was live in. A deed
carries the time it was produced. The tracker's logbook carries the time of each note, state change
and claim. The seat hands the reader that as data. Each recalled memory carries its age in words,
such as ``today`` or ``3 weeks ago``. ``ljos timeline ID`` merges the three stores into one dated list.
``ljos search --as-of TIME`` asks the pack as it was at an earlier time.

A reader is a poor calendar. A store that knows every date is a good one. So the store does the
arithmetic, and the reader reads the order.

Handover that can be checked
============================

|image4|

A handover is a BagIt bag. It holds the tracker slice, the pack's atoms, and the deeds both
cite. Each deed carries its inclusion receipt against the log head. The manifest is signed when the
sender has a key.

The receiver checks three things in order. The bag arrived as written. The deeds were in the
sender's log before the handover. A key the receiver accepts signed it. Only then are the atoms
imported, trust rows included. Learning travels with its evidence.

The post-commit note
====================

``ljos git-hooks install`` adds one post-commit hook. On the first commit, it opens
the sitting or names the one already open. It notes the commit's SHA on the held ticket. It never
refuses a commit.
A runner's hook does not write this note, so a commit made from an agent is noted once.

Model and runner agnostic, human readable
=========================================

ljos runs without a model unless Jev is on. The stores are files a person can read: Org headings,
one JSON object a line, a content-addressed directory. Any agent that can run a command or call a
Model Context Protocol tool can work the seat. A person can do the same from a shell or an editor.

The seat does not know the runners. It knows one thing every runner does: it connects and says its
name. A new runner needs no table anywhere. ``ljos onboard --example`` lists the shapes ljos knows.
A runner it does not know can be described once in a runners file under ``~/.config/ljos``.

The agent is told how, in one text. ``ljos protocol`` prints the short form a seat reads at
session start. ``ljos protocol --full`` prints the whole text. ``ljos onboard`` installs that
text as a skill, and the server serves it at ``ljos://protocol``. It says which store answers
which question, the order of verbs in a sitting, and the refusals.

The pack's token
================

The seat sends its pack token only after two refusals from the address the writer's URL resolved
to. The first has no token. The second has a token of the same shape that is not this seat's. Both
have to answer 401. A process of the same user can read the token file, so this check cannot tell
that process from the writer. It stops a stranger that took the port.

Where it sits among memory systems
==================================

Mem0, Zep, MemGPT, A-MEM and HippoRAG put a model in the write path. A model reads a conversation,
extracts facts, and decides what to add, update or delete. ljos does not. What it keeps as a belief
is what someone said with ``remember`` or ``prefer``, stored as written.

That choice has a cost. A model that reads a transcript finds facts nobody said to remember, and on
chat-log benchmarks that coverage is most of the score. What an agent writes is stored with its
label, agent-derived and unreviewed, so a reader can tell it from what the person said.

Forgetting here is by review, not by age. Time is data, as in Zep. Retrieval is a panel of scorers
fused together, and every hit says how many scorers named it. Above the pack, the seat adds what a
memory alone does not have. Votes settle under trust that learns. Deeds record what the work
produced. A claim graph says who holds what. A handover is one another seat can check.

.. |image1| image:: _static/seat.svg
   :width: 100.0%
.. |image2| image:: _static/memory.svg
   :width: 100.0%
.. |image3| image:: _static/island.svg
   :width: 100.0%
.. |image4| image:: _static/handover.svg
   :width: 100.0%
