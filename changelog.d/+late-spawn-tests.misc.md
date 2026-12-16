Tests now check whether each late tracker stop killed its child.
They also check that a late claim already on the ticket is not run
again, and that a retry ending right at its budget still runs.
