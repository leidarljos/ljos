A word page that then saw a failed encode said the encoder had not
answered yet.
The page now says the encoder failed, names the writer's reason when
one is sent, and says the rows match words.
An empty page says the same sentence.
A print-time status read that the writer sheds keeps that failed
encode and the writer's reason.
A later status that shows the child answering or still loading
replaces the stored failure on the page `ljos search` prints.
`ljos recall` and `ljos_search` keep that failure, and the writer's
reason, when a later read is shed or shows the child answering or
still loading.
`ljos search`, `ljos recall`, and `ljos_search` all use that sentence.
A child with time left, in `remaining_ms` or `eta_ms`, counts as
loading even when `answering` is still true.
A fast search on that status reports loading on `ljos search`,
`ljos recall`, and `ljos_search`.
A search that runs out of time then says memory is warming up.
A reported time left of zero is not a load, and a warm child that
times out still says memory is busy.
`ljos search --as-of` and `--rerank` keep the pack order while the
encoder loads, including a row that shares no query word.
A dated `ljos_search` does the same, and its reading does not call
those rows word matches.
An empty `ljos_search` page while the encoder loads names the
`ljos search` command to rerun, not the MCP server's own command.
A new `ljos_search` or `ljos_recall` call starts with no failed encode
from an earlier call on the same worker thread, so a shed status read
does not report an earlier call's reason.
