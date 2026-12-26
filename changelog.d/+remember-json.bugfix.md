`ljos remember --json` prints one lesson as that lesson, including a
duplicate or a queued lesson with no id.
A split is one document with `claims`, `stored` and `queued`, and
`failed` when a chunk was refused.
`ljos_remember` queues a lesson when the pack is not answering and
returns that queued line.
