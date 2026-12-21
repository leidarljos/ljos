`ljos search --as-of` and `--rerank` apply the same relevance filters
while the encoder is loading as they do once it has answered.
A lesson that shares no topic word with the query is left out on both,
so a kiln-only store returns no hits for `a tuesday weather report`.
A failed or missing encoder on `--as-of` or `--rerank` ranks by words
first and then applies those filters, so rows the word ranker already
dropped stay out even when a warm search or dated `ljos_search` keeps
them.
When the filter empties a failed `--as-of` or `--rerank` page by
dropping another seat's row, stdout prints
`Nothing relevant was found.` and stderr names
`packset stop && packset ensure`.
When it empties that page of this seat's rows, stdout prints the
ordinary `Nothing matched` page.
An empty missing-encoder page prints no rank line, and an empty-store
page names `ljos remember "LESSON"`.
A dated `ljos_search` applies those filters without word ranking
first.
Both loading pages stay a semantic ranking, so they are not called
word matches.
