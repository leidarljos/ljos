A `LJOS_CLAIM_GRAPH_WAIT` too large for the clock no longer panics
`ljos finish`; that wait bounds nothing, and a shorter armed budget
still ends it.
