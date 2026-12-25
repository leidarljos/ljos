A judge call ends inside `budget_ms` also when its host drops packets,
and a busy server is asked again while time is left.
A judge that fails three times in a row is left alone for a minute,
then longer.
A partial answer is no longer cached or counted as `ok`, a failed
reply's cost is counted, and the judge log names why a call failed.
Words that look like credentials are taken out of a prompt or a turn
before a judge sees it.
`ljos due --judge` asks about a claim without newer ones whether it
states a lasting fact, which is answered right more often than one
question for both cases.
