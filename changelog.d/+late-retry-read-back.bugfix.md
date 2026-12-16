When a tracker command was still starting as its wait ran out, the
retry now reads the ticket back first.
A `release`, `update`, `close` or `cancel` that already landed then
does not run a second time.
When the ticket cannot show whether the write landed, ljos stops and
says to check `ljos show ID` instead of running it again.
A command that started and then stalled still retries as before.
A tracker wait over about 3.9 s now leaves room for one retry.
