`ljos doctor` names the default waits when `LJOS_PROBE_WAIT` is not a
whole number of seconds above zero, the sync budgets when
`LJOS_USER_RULES_SYNC_MS` is not a whole number of milliseconds above
zero, and the clock when `LJOS_CLAIM_NOW` is not a timestamp with a
zone, such as `2026-12-19T01:00:00Z`.
A padded `LJOS_MCP_ROW_CAP` still overrides `mcp.row_cap`, and that
file row names the cap in effect.
