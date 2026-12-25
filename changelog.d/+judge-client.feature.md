A chat judge answers under a JSON schema, and its probability is read
from the tokens the model weighed.
An endpoint without token probabilities is asked for whole percents,
and one without schemas in words.
`usd_per_mtok_out` prices a judge's output, and `[params]` adds
parameters to its request.
`ljos doctor` names a judge setting that does nothing, a judge that
cannot be asked and why, how the last calls ended, and answers that
come later than the prompt hook waits.
