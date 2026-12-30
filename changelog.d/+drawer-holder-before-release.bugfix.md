`ljos release` and `ljos finish` leave a claimed node of another seat
as `claimdag get` reported it.
That release stays uncalled, the node stays claimed, and the
not-assignee refusal still runs.
This seat's older tag is released when the graph names that tag, and a
failed write puts that actor back.
