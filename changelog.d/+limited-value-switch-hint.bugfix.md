A switch after `--limit`, `--priority`, `--type`, `--kind`, `--quorum`
or `--deadline` keeps clap's missing-value error, as in
`ljos list --limit --json`.
An unknown word after any of them, as in `--priority --1`, gets the
unknown-flag line.
It no longer gets a joined `--flag=--word` form.
