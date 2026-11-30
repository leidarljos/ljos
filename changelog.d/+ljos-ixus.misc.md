The macOS MCP job fetches each sibling named in `.github/sibling-pin` with `GIT_TERMINAL_PROMPT=0` and builds it with `cargo build --locked`.
The job restores those binaries from the Actions cache when that pin file is unchanged.
`cargo test` on that job passes `--locked`.
