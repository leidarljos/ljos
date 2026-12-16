A tracker command that started and then stalled past its wait now has
its ticket read back before the retry.
A `release`, `update`, `close` or `cancel` that already landed does
not run a second time.
When the ticket cannot show whether the write landed, ljos stops and
says to check `ljos show ID` instead of running it again.
