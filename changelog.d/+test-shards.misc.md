The CI `test` job runs the workspace tests in three shards, `lib`,
`runner` and `rest`, and the job named `cargo test` passes only when
every shard passes.
`scripts/test-shard.sh --check` fails when a test target runs in no
shard or in two.
