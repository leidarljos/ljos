Unratified agent-written user rules (`basis = "agent"` without an
operator grant) now carry a 14-day `due_at` TTL and stop firing in
guards, prefaces, and `ljos rules` once expired;
`ljos prefer --user --review` now lists live post-cutoff agent-written
rules alongside held pre-cutoff rows, and
`ljos prefer --user --review --keep ID` run from the person's terminal
ratifies them to `basis = "person"` with no expiry.
