A late tracker retry now reads the ticket back first.
It skips the retry when the write already landed, so `release`,
`update`, `close` and `cancel` run once.
When the ticket cannot be read, ljos stops and says to check
`ljos show ID`.
A tracker wait over about 3.9 s now leaves room for one retry.
