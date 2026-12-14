A mail command that asks the pack before it writes keeps its line that
says nothing was written, instead of the line that names how to start or
install packset.
It still exits 75 when `packset ensure` can start the writer.
The prompt hook's mail line carries the pack's error and names
`ljos inbox` to check again.
When the pack is not listening, the hook keeps that line, and the line
that says the pack writer is not answering follows it.
A writer with no version that stores the mail probe is asked to delete
it.
