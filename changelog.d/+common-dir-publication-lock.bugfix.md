Linked worktrees of one Git repository share one publication lock.
A second push waits on that lock, or leaves a pending mark when a live
holder is already pushing the same branch, instead of starting another
`git push`.
