An empty `ljos search` page with no encoder names the install step.
When the install command is `cargo install` or `cargo binstall`, the
line names that command.
When the only download is fetched and run, the line names the install
page and `ljos doctor`.
The line does not say the rows were matched by words, because the page
has no rows.
Over MCP, the first empty `ljos_search` reading keeps that install
line, and a later one keeps `The encoder is not installed.` without
the command.
`ljos recall` with no encoder prints that install sentence on stderr
and in its `--json` `reason`, whether or not it shows memories,
instead of the word-match sentence.
