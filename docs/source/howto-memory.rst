:description: Keep the cards, record a number that is measured again and again, and retire a memory with its reason.
:cover: https://leidarljos.github.io/ljos/_static/og.png

===================
Keep memory current
===================


Remember a lesson
=================

``ljos remember`` stores one lesson as written. A claim is two sentences at
most, counted the same way the pack counts them, so an abbreviation or a
decimal does not start a second lesson. A longer text is stored as one
claim per pair of sentences. The command says it was split, then prints
each stored id and its text, and names ``ljos search``.
The pack's limit is 29 words a sentence. A sentence the person types is
kept, and ``ljos remember --verbose`` names the count and the limit.
A sentence from anywhere else that passes that limit is kept on this
machine only. The command says the pack refused it, that ``ljos search``
still finds the copy, and that the hook does not show it. Split the
sentence and remember each part.
``ljos recall ISSUE`` with no lesson on that issue says so and names
``ljos search`` and ``ljos remember``. Lessons that matched the title or
the issue's tags, and were not filed on the issue, are listed under
Related, with shown N of M. An id the tracker does not hold names ``ljos search``,
``ljos ready`` and ``ljos file``.
With no ``LJOS_SEAT``, the command says no seat was named and uses
the login name, or a short stable name when that login is missing.
The line is printed once. Set the seat before a lesson you want
under your own name.

A pack that answers 503, or 429, or a JSON ``code`` of ``busy``, ``queue_full``,
``locked``, or ``lock_timeout``, is asked again for ``LJOS_SEARCH_BUSY_WAIT``
seconds (2 when unset, ``0`` does not wait). The pause grows. A ``Retry-After`` in whole seconds, or a JSON ``retry_ms``
number, is one pause when it is longer than the growing pause and still fits
in the time left in that bound.
Words in the body are not that signal. A lesson that is not public is written to
``~/.local/state/ljos/note-queue.jsonl`` before the pack is called, so a
busy or absent pack does not drop it. A public lesson is not queued. When the pack is busy the command exits 1 and prints :literal:`Nothing was stored. Run \`ljos remember\` again.` When the pack does not answer the command exits 1 and prints :literal:`remember: the pack did not take it, and a public lesson is not queued. Run \`ljos remember --public\` again.` When the pack stays busy, a lesson that is not public
exits 0 and prints ``Queued; indexing waits for the pack.`` A later
ljos command sends the copy, and it stays queued if ljos is not run again. A second send does not
store another lesson. The queued copy keeps the ``--valid-from`` and ``--valid-to`` window. A send that returns a different atom leaves that row queued and prints one warning.
A refusal on content names the case: size, or policy.
A lesson that duplicates an atom already in the pack prints that atom id.

Keep the cards
==============

Cards are two files you write in the working directory: ``USER.md`` and
``MEMORY.md``. ``LJOS_CARDS_DIR``, or ``ljos cards --dir``, names another directory.
``ljos cards`` prints the files. It does not write them. With neither file
it names the directory. The pack is where the seat writes.

Keep a number
=============

A number the seat measures again and again, a benchmark score, a hook
latency, a count of open tickets, is a habit. A reading is one verb.
Here is one example:

.. code:: console

   $ ljos habit mab-cr-all 0.535 --unit acc --every 7d --source example-0000
   remembered (habit): habit mab-cr-all stands at 0.535 acc (example-0000).
     id 7b1c0e5a, next review 2026-09-22 10:00 +00:00
   mab-cr-all: first reading, 0.535 acc
   $ ljos habit mab-cr-all 0.579 --unit acc --every 7d --source example-0001
   remembered (habit): habit mab-cr-all stands at 0.579 acc (example-0001).
     id 9e0a41d2, next review 2026-09-30 09:12 +00:00
   mab-cr-all: was 0.535 acc (8 days ago), now 0.579 acc
   $ ljos habit
   mab-cr-all  0.579 acc   +0.044 since 0.535 (8 days ago) today   next reading in 7 days  example-0001

The second reading supersedes the first, so the pack keeps one live value
for a habit, and ``ljos search mab-cr-all --as-of 2026-09-15`` still answers
what it stood at then. The cadence is the reading's review clock: when a
week passes with no new reading, ``ljos due`` lists the habit and the hook
says so once a session. The sheet a paper's table is written from is the
pack, and it is dated.

Close what a later lesson replaced
==================================

.. code:: console

   $ ljos consolidate
   closes 3f9c…  The default fuse is Borda.
       for 51ee…  The default fuse is CombMNZ.
   1 of 97 live memories would close; `ljos consolidate --apply` closes them
   $ ljos consolidate --apply
   closes 3f9c…  The default fuse is Borda.
       for 51ee…  The default fuse is CombMNZ.
   1 of 97 live memories closed

A write closes the earlier claim it rewrites on arrival (same opening
words, a new object; a correction; an explicit supersedes). A pack written
before that rule, or filled by a handover, has pairs the rule never saw;
``consolidate`` reports them, ``--apply`` closes them. The closed claim keeps
its window: ``ljos search --as-of`` finds it at the time it was live.

Retire a claim with its reason
==============================

.. code:: console

   $ ljos search "lexical default"
   $ ljos forget a6ae2751 --why deed-review-2026-09

Copy the id from ``ljos search``. Eight hex characters are enough, and more when several memories share them. ``ljos show`` opens that id, including a ``local:`` id.
``--why`` is a deed id. Omit it when you have no deed. An id the pack does
not hold names ``ljos search`` again.
``ljos memories review --edit ID --text TEXT`` writes a new row and keeps
it. ``ljos memories list`` leaves that row out. ``ljos memories list --all``
shows it, and the edit line names ``ljos forget`` for the new id. An id
that matches nothing names ``ljos memories list --all --user`` and
``ljos search``.
The pack tombstones the claim and records the deed that withdrew it.
Disagreeing with a claim is not showing it wrong; a retraction names its
evidence.
