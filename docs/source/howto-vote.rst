:description: Cast ballots as seats and personas, settle them, and set or move the trust rows.
:cover: https://leidarljos.github.io/ljos/_static/og.png

==========================
Vote and settle a decision
==========================


Vote with personas
==================

.. BEGIN ljos-sample vote-personas

.. END ljos-sample vote-personas

Each brief goes to its own subagent or run, which casts as its persona.
With ``$id`` as the ticket,
the reviewer's runs ``ljos vote $id --for hold --used none --as reviewer`` and the
reader's ``ljos vote $id --for ship --used none --as reader``. One session may cast
both, and each name counts. The seat casts its own ballot, then runs ``ljos consensus $id``:

.. BEGIN ljos-sample vote-ballots

.. END ljos-sample vote-ballots

The verdict says whether the ballots settle, and what is missing.
The option that lost got a ticket of its own, so the objection stays open until someone answers it.
The settle line is the count after each voter has weighed the others.
Without ``grep``, the command prints how it got there: who cast each ballot, the influence of each voter and the trust it used.

Each persona is one atom in the pack; its ballots carry its name. The
settle takes its anchor, never below the 0.5 every other voter on the
ballot, the seat too, settles at: the reviewer at 0.2 settles at 0.5 and
counts as much as a seat, and the reader at 0.8 moves most of the way
toward the others. A trust row scoped with ``--about docs`` weighs only on issues whose title says ``docs``, and ``--about`` is
also what seats a persona: ``ljos panel ISSUE`` and the ``run_a_panel``
prompt brief only the personas whose domains the issue's title or its
island names, and every persona when none does.

A persona keeps its own tree over the seat's facts. ``ljos remember --as NAME`` writes into the set ``persona-NAME``, where the duplicate and
replacement rules run among its own conclusions and never against the
seat's or another persona's; the seat still reads every set. ``ljos island CUE --as NAME`` walks the pack through that persona's link
weights, and with ``--fire`` tightens the paths it walked under its own
name (``link_weights_by``), leaving the seat's weights as they were. Two
personas that read the same island differently end up with different
islands over the same claims.

Cast a reviewer's ballot from its own run
=========================================

Each reviewer is its own subagent or run, such as a cloud runner or a CI job, and casts its own ballot rather than reporting a verdict in prose.
A subagent's ballot binds the parent session plus the subagent, ``SESSION:AGENT``: the ``agent_id`` the terminal harness's hook sees, or the command harness thread under its root session.
An opencode subagent is a session of its own.
Two subagents of one session count twice, and the parent and a subagent count as two.
A subagent that wrote a candidate can vote, and that ballot counts.
A run on another machine needs ljos and the tracker there.
``ljos cloud up`` installs ljos on that machine and clones the shared tracker repository that ``LJOS_TRACKER_REMOTE`` names, so the ballot is pushed where the other runs fetch it.

.. code:: console

   $ ljos cloud up
   $ ljos vote demo-1 --for ship --confidence 0.8 --used none

With no ``LJOS_TRACKER_REMOTE`` and no ``LJOS_CLOUD_AGE_SECRET``, ``ljos cloud up`` still exits 0.
The binaries are installed either way, and push mode stays off.
The command names each missing variable:

.. code:: console

   $ ljos cloud up 2>&1 | grep 'is unset'
   tracker: LJOS_TRACKER_REMOTE is unset and no tracker checkout is in the workspace, so this machine has no shared tracker
   cloud age: LJOS_CLOUD_AGE_SECRET is unset, so no identity for scope cloud was written. Set LJOS_CLOUD_AGE_SECRET to the name of the variable that holds the age identity.

Set those and run the command again when the ballot has to reach the other runs.
A machine that only needed the binaries can leave them unset.

The run's harness id is recorded with the ballot. A later ballot by the same name replaces the earlier one.
Two distinct ``CLAUDE_CODE_SESSION_ID`` values are two sessions, and each voter name still counts once.
A persona ballot and a Jev ballot count in the verdict and toward a protected push.
See :doc:`Read the command check <howto-command-check>`.

Settle under the pack's trust
=============================

``ljos consensus ID`` reads the live trust rows and passes them to the
settle (and to the tracker's, with ``--compare``). When the ballots do not settle a choice for a push yet, the first verdict line names that issue in its ``ljos vote`` command. To anchor voters to their own ballots (Friedkin-Johnsen) on the
model crate alone, pass the rows as JSON tuples:

.. BEGIN ljos-sample vote-settle

.. END ljos-sample vote-settle

Set trust by hand
=================

.. BEGIN ljos-sample vote-trust

.. END ljos-sample vote-trust

One row, one weight in (0, 1], the deeds it rests on. A later row for the
same pair supersedes it.

Move the trust rows without an outcome
======================================

.. BEGIN ljos-sample calibrate

.. code:: console

   $ ljos calibrate -p demo
   ljos-consensus is not on PATH. Install it with
   `cargo install --locked ljos-consensus`.
   $ ljos calibrate -p demo
   alice weighs bob at 0.917
   alice weighs carol at 0.643
   ...

.. END ljos-sample calibrate

The command needs one project issue with two or more ballots. With fewer it
names that and exits 1.
Every issue of the project with two or more ballots is an item; Dawid and
Skene's estimate gives each voter an accuracy from how often it agrees with
the answer the others make likely, and each accuracy becomes the weight
every other voter gives that voter. Run it once a project has a few voted
issues, and again when it has many more.
