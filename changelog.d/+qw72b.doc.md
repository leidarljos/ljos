Under a runner, `judge_line` labels a hold-record write.
It also labels a protected-branch push while the ticket still awaits a settled consensus.
The labeled command runs.
`git commit`, `merge`, `rebase`, `cherry-pick`, `revert`, `am`, `pull`, and a topic `push` stay outside that label.
One active seat settles a protected push only on a go.
`revise`, `reject` and `block` leave that push unsettled.
With two or more names, or an empty roster, the push warns until the names reach a settled consensus.
The default `quorum` is 2.
A user or seat layer can set another number.
A repository layer can raise it.
`pre-push` returns an error when the ref list or a commit cannot be read.
`git push` aborts when that hook exits non-zero.
