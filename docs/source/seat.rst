:description: This crate is one habitat. The seat that sits on it is ljos. Citing a deed names it; the bytes stay in deedar. The ticket stays open until vissue closes it.
:cover: https://leidarljos.github.io/ljos/_static/og.png

===========
In the seat
===========


.. _in-the-seat-1:

In the seat
===========

This crate is one habitat. The seat that sits on it is
`ljos <https://leidarljos.github.io>`__. Citing a deed names it; the bytes stay in deedar. The ticket
stays open until vissue closes it.

============================================= ============== =============================================================
Question                                      Crate          Site
============================================= ============== =============================================================
What did the human freeze?                    cards (files)  `cards <https://leidarljos.github.io/handbook/cards/>`__
What does this seat know, standing?           packset        `packset <https://leidarljos.github.io/packset/>`__
What did this unit produce?                   deedar         `deedar <https://leidarljos.github.io/deedar/>`__
What does this node stand on, and who agrees? tracker        `tracker site <https://vissue.rgoswami.me>`__
What is this session handing out?             claimdag       `claimdag <https://leidarljos.github.io/claimdag/>`__
Who agrees, weighted?                         ljos-consensus `consensus <https://leidarljos.github.io/consensus/>`__
May this argv run?                            ljos-policyd   `ljos-policyd <https://leidarljos.github.io/ljos-policyd/>`__
============================================= ============== =============================================================

``ljos sitting`` opens: doctor, sync when the repository names a scope, cards, due, island, blockers, playbook, workflow when the issue carries one, panel when the issue is a decision, recall, timeline, reclaim, claim. The reclaim step, printed before claim, hands back claims quiet longer than ``LJOS_LEASE_SECS`` (900 by default, 0 turns it off) whose conversation is gone.
A decision on a pack with no personas gets one panel line that says so and names ``ljos persona NAME --anchor A --view ...``, not an error and not a set of briefs.
The panel reads the pack within the interactive pack budget (``LJOS_PACK_TIMEOUT_MS``, else ``PACKSET_TIMEOUT_MS``, else four seconds, and at most five), not what is left of the sitting's one-second memory read, so the time doctor and the earlier sections take does not leave it without an answer.
``ljos finish`` ticks a ``checklist`` heading with no recorded signoff step done, and the claim on its parent stays. A recorded signoff step stays TODO until its checks pass. A ticket that is not a checklist heading closes via ``ljos finish ID --close`` after its checks pass. Regular work needs a verified deed. A single holder may close when consensus has too few ballots. That close gets ``double_check``. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close. With ``--close`` on a ticket that is not a checklist heading and a status of ``done`` or ``cancelled``, it completes the node and closes the ticket. Walk: `Sit <https://leidarljos.github.io/docs/sit/>`__ \| `First write <https://leidarljos.github.io/docs/start/>`__.
