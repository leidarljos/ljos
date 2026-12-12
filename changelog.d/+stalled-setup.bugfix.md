A stalled push setup now aborts a rebase or merge left in the tracker checkout.
It does so only when the commit lock is free.
A failed fetch now names a failed `git rebase --abort` in the push error.
