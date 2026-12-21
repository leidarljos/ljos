The first search after packsetd stops an idle encoder waits for the
encoder to start.
`ljos search` asks for the cold budget instead of the 3 s warm cap.
A non-hook `ljos recall` leaves the 1 s hook budget for its command
budget.
`ljos recall` stays inside its command budget, 4 s by default and 5 s
at most.
Hook recall keeps its 1 s budget.
A cold search that still times out says memory is warming up in
`ljos search`, `ljos recall`, and `ljos_search`.
Recall and `ljos_search` said memory is busy before.
When a search returns word matches while the encoder starts, the
command now searches again once status says the encoder answered.
Only a true `answering` counts as an answer, so a failed encode stays
a word page and ends the wait for the encoder.
A status read that the writer sheds or lets time out is asked again, a
few times, inside the clock that is left.
A page that stays word-ranked after the encoder answered says the
encoder is ready and to search again.
The line follows the latest status the command read, also for a page
with no rows.
The environment reference, the skill, and the protocol page name the
cold budget and the warming line.
An error that only mentions packset, port 8761, or the encoder reports
the failure instead of reading as memory busy.
