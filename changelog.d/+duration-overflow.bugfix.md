`reap --idle` and `release --older-than` refuse a duration that does
not fit in a timestamp, and `reap --idle` must be at least one minute.
A cloud lease that does not fit is not treated as already elapsed.
`wake --timeout` cannot be larger than a timestamp.
`memories prune --days` and `release --days` refuse a negative count,
and a day count that does not fit a date is not applied.
`vote --confidence`, `persona --anchor`, `finish --beta`,
`learn --beta`, `learn --share` and a trust weight must sit in the
range their help names.
