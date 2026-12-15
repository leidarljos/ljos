A finish whose claim graph does not answer now removes the ticket's
claim-pending file, whether or not it hands the ticket back.
Later notes and finishes on that ticket no longer claim it again.
A finish no longer prints a claim-pending line for a claim it removes.
A close the claim graph completes, or finds no node for, now removes the
claim-pending file too.
Later notes on the closed ticket no longer claim it again.
