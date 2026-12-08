A cold search takes the `min` of `COLD_SEARCH_BUDGET` (15 s) and the time left minus `SITTING_AFTER_LISTING`, and stays at least `SITTING_PACK_READ` (1 s).
`SITTING_AFTER_LISTING` is `SEAT_ANSWER_BUDGET` plus `BALLOT_PROBE` plus three `HABITAT_PROBE` waits plus `SITTING_TRACKER_RECALL`, 10.4 s.
`LJOS_MCP_TIMEOUT_MS` or `LJOS_MCP_TIMEOUT` arms the CLI sitting wall for a CLI sitting.
`ljos protocol` names the 2 s wait in `== recall` and the stall line `recall: tracker did not answer in 2s; nothing was written`.
