`buffered_response` rounds time left before its deadline up to a whole millisecond for `poll`.
A remainder under 1ms stays a positive timeout, and `unwrap_or(i32::MAX)` caps the value when `i32::try_from` fails.
`wait_exec_open` and `wait_rules_read` round a deadline remainder up the same way.
