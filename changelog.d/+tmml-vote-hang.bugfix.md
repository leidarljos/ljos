Three `vissue vote ID --json` reads in `ljos finish` return when they
run out of time.
They are the decision `--close` read, the panel-child read of a
workflow parent on `--close`, and the `--outcome` read.
A decision `--close` with nobody present and no cross-seat close grant
is refused when its read times out, and the ticket stays open.
A workflow `--close` whose panel-child read times out is refused, and
nothing is written.
When an `--outcome` read times out, `ljos finish` says reading the
ballots ran out of time or that they were not read, and continues.
A call the deadline stopped counts as a timeout, and so does the line
`vissue timed out`.
Any other `vissue` error, such as `connection timed out`, fails the
ballot read on a decision `--close` and on `--outcome`.
A split is refused for every caller, including a decision `--close`
with nobody present and no cross-seat close grant that already counted
two ballots.
That unattended decision `--close` still refuses fewer than two
ballots.
`ljos_finish` reports a decision close refused for unread ballots as a
refused close, and no longer tells the caller to pass `close`.
