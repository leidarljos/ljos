The shard script test now checks that the `test` job keeps `fail-fast`
off, that `MCP tool list size`, `Doc samples` and
`Doc export builds under Sphinx -W` stay on the `rest` shard, and that
`scripts/test-shard.sh` enables `set -e`.
The `cargo test` job check requires `!= "success"` and rejects
`failure`, `cancelled` and `skipped`.
