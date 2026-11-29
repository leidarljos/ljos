`ljos remember` writes a non-public lesson into the note queue before it calls the pack.
One non-public remember writes one queue row.
A busy or absent pack leaves that row in the note queue and the command exits 0.
The row records the persona, the transient horizon, the validity window, the issue and the atoms it closes.
A busy pack prints `Queued; indexing waits for the pack.`
A pack that does not answer prints that the write is queued for a later call.
A `--public` lesson is not queued.
When the pack is busy that command exits 1 and prints ``Nothing was stored. Run `ljos remember` again.``
When the pack does not answer that command exits 1 and the line says a public lesson is not queued.
`LJOS_SEARCH_BUSY_WAIT` bounds those retries, including a value past three seconds.
The pause grows. A Retry-After in whole seconds, or a JSON retry_ms number, is one pause when it is longer than the growing pause and still fits in the time left in that bound.
A later ljos command sends that row. It stays queued until the next ljos command.
The same text queued again with a different seat, persona or horizon is sent as its own lesson.
A pack that already stores the same text with a different persona or horizon still receives the queued lesson.
A send that comes back as a different atom leaves that row queued and prints a warning.
With `PACKSET_URL=off`, that lesson stays queued, the command exits 1, and the line names the queued lesson.
