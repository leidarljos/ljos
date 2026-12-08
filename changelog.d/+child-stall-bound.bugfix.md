A child deadline under an armed tool bound returns that stall line.
`call_deadline::stop` runs when no tool bound is armed.
A retry reads `wall_left` again and returns `{bin} timed out` when the next attempt exceeds the time left.
A bound that reaches zero during the wait is marked spent, and `failure()` records the line that wait returns.
`output_within` records the stall line it returns when the tool bound is spent.
`bounded_output` returns `hook budget spent` when a thread wall is the clock, and the stall line when the call cap is the clock with tool time left.
`ljos_note`, `ljos_digest`, and `ljos_finish` report a stalled read in the tool error or the text.
