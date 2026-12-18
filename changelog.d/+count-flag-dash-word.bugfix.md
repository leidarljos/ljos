After a flag that needs a count, a time or a priority, an unknown word
that starts with two dashes gets the unknown-flag line.
A word close to a real flag gets it too.
`ljos list --limit --hello` no longer names `--help` as the closest
flag, which would repeat the command without the count.
This covers every numeric flag, and `--priority`, `--type`, `--kind`
and `--deadline`.
A switch after one of them keeps clap's missing-value error.
