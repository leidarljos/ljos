`LJOS_MCP_ROW_CAP` sets how many characters of each search row the
`ljos-mcp` tool keeps.
The `[mcp] row_cap` key in `ljos.toml` sets it when the variable is
unset or empty.
Later files win in the same order as `idle_drop` and `orphan_idle`.
The default is 4000, as before.
A whole number above 100,000 is clamped there.
