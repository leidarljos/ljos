Restored binaries are kept when `--version` exits 0 and the first line matches the pin.
On a miss or a mismatch the job fetches that row and builds it with `cargo build --locked`.
`cargo test` on that job passes `--locked`.
