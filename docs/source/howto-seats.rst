:description: Add a seat to the tracker and grant it the right to close named tickets.
:cover: https://leidarljos.github.io/ljos/_static/og.png

===================================
Add a seat and let it close tickets
===================================


The tracker's ``vissue.toml`` lists the seats. ``ljos seat add NAME`` writes the row,
so nobody edits the file by hand. Any valid seat can write, listed or not.
The first ``seat add`` starts the list. A ``vissue.toml`` that does not read
refuses every write.

Name the seat you are, and add it before any other:

.. code:: console

   $ export LJOS_SEAT=alice
   $ ljos seat add alice
   $ ljos seat add carol

``ljos seat`` prints the name in use, or ``none`` when no seat is set and reads use every seat.
A write with no name set uses the login name, or a short stable name when that login is missing, and the first write says so.
The recent-write fallback applies only to a session id recorded with that write; it does not give the seat to a later session with another id.
Adding a seat while the list is empty also lists the seat that ran ``ljos seat add``.

A ``checklist`` heading with no recorded signoff step is ticked done, and the claim on its parent stays. A recorded signoff step stays TODO until its checks pass. Close a non-checklist ticket with ``ljos finish ID --close`` (or MCP ``ljos_finish`` with ``close: true``) after its checks pass. Regular work needs a verified deed. A single holder may close when consensus falls short. That close gets ``double_check``. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close. To cancel, use ``--status cancelled --close`` when no child is open and ballots are not split.
Standing grants in ``vissue.toml`` govern protected pushes (legacy ``close=`` rows remain parseable). Here a person says in their own words that carol may push
on tickets she filed or has claimed, and alice writes it down. ``--via`` has to be the seat
this command runs as:

.. code:: console

   $ ljos seat grant carol push=own --quote "carol may push what she files" --at 2026-10-29T02:00:00Z --via alice

The row lives in ``vissue.toml``. It holds the quote, the time, the recorder named by ``--via`` and
the tracker commit. A grant edited into the file by hand is ignored.
A seat cannot grant itself ``push=own``. A seat may record a named-ticket push grant for itself:

.. code:: console

   $ export LJOS_SEAT=carol
   $ ljos seat grant carol push=day-ab12 --quote "Yes, push day-ab12 when CI is green" --at 2026-10-29T00:00:00Z --via carol

Every protected push that uses the grant cites the record.

A seat that holds a ticket notes it with ``ljos note "TEXT"`` and ends it with ``ljos finish --lesson "..."``.
Pass an id to name a different ticket. With no ticket open, both exit 1 and name ``ljos sitting ISSUE``.

``ljos release ISSUE`` gives one ticket back. The ticket stays open.
Releasing a ticket another seat claimed names that seat and ``ljos send``, and releasing an unclaimed ticket names ``ljos claim``.
A pile of quiet claims is one command, ``ljos release --stale``.
It releases every claim this seat holds that has been quiet longer than the hand-back window (``LJOS_LEASE_SECS``, 900 seconds) and whose conversation is not running on this host.
Another seat's claim stays. The ticket stays open.
``--older-than 2h`` sets the window. ``--dry-run`` prints the count and changes nothing. ``--verbose`` prints one line per ticket.
