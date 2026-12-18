`ljos list --limit -1`, and the same spaced form on `ready`, `search`,
`timeline`, `conflicts` and `hubs`, now says that the flag does not
accept that value, as `--limit=-1` does.
`-n -5` and `file --priority -1` print that same line.
A signed or fractional flag now takes a spaced negative number as its
value.
`file --type` and `--deadline` take that spaced number too.
A number such a flag takes no longer hides a refused one after it, as
in `search x --min-score -1 --limit -1`.
A word such as `-x` still gets the no-flag line.
So does a number with no such flag before it.
