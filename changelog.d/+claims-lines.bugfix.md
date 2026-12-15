`ljos claims --mine` or `--stale` with a word that goes to
`vissue claims` now exits 2.
The line reads the first word after ljos's own flags, `--json` and a
`--days` value.
It names that word when it is `--agent` or a `vissue claims` flag.
Any other word gets the line that says the words are passed.
`ljos claims --mine demo` and `ljos claims --mine demo --root` both
get it.
`ljos claims --mine --root` and `ljos claims --agent ada --mine` named
`--by` and `-p`, and exited 1.
An own flag after an unknown word now skips the value after `--agent`
and stops at `--`.
So `demo --agent --json --mine` no longer names `--json`.
A `--` where that value goes stops it too, so
`demo --mine --agent -- --root` no longer names `--root`.
A flag value, or a word after `--`, now goes to `vissue claims` as
typed.
So `--prefix --agent` keeps `--agent`.
`--no-rote=/x` now suggests `--no-route`, which takes no value, in
place of `--no-route=<value>`.
