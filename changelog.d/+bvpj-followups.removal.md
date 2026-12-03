`reads_that_spoil`, `ballot_traces` and `candidates_in` are removed.
Nothing in production called them.
`reads_that_spoil` was called by its own test.
`CandidateNote`, `parse_candidate` and `candidate_verifies` were called by `verified_candidate`.
`candidates_in` called `verified_candidate`.
Nothing in production called `candidates_in`, so that cluster is removed.
Tests no longer export `LJOS_UNSIGNED_BALLOTS`.
