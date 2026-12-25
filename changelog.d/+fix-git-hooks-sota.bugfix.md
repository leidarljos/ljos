Prepend the `pre-commit` gate block so hooks that exit early still run
`ljos git-hook pre-commit`, unlink the `post-rewrite` temporary stdin
copy after rewinding standard input, emit a clear error when
`pre-push` cannot create its temporary file, and chain only the four
active hooks (`pre-commit`, `post-commit`, `pre-push`, `post-rewrite`)
in a user-owned `core.hooksPath` while pruning stale no-op blocks from
inactive hooks.
