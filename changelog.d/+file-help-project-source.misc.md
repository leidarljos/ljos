`ljos file --help` now says that `file`, `file --top` and
`file --from` print `project NAME: SOURCE` on stderr when no `-p` is
given and the project comes from `LJOS_PROJECT` or `vissue identity`,
and that a typed `-p` prints no such line.
