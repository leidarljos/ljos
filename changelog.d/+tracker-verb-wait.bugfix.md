Tracker verbs now wait on `vissue` for `LJOS_TRACKER_VERB_WAIT`
seconds, 15 when unset, instead of at most 4.
A slow tracker under load no longer fails every write.
The wait still stops at `LJOS_TRACKER_LOCK_WAIT`, an armed budget,
`LJOS_CALL_TIMEOUT`, and the time left in a CLI `ljos finish`.
Readiness probes in a sitting wait `LJOS_PROBE_WAIT` seconds when it
is set.
A finish gives the claim graph `LJOS_CLAIM_GRAPH_WAIT` seconds, or 3
while that is unset.
When the claim graph runs past that wait, a finish without the
quiet-graph line names the wait.
