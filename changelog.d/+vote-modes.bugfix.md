`ljos_vote` refuses a choice together with `--jev` or `--withdraw`,
and a withdrawal together with a confidence, a used list, an
expectation or `--jev`, before it writes.
A ballot choice with a control character or `` ` used=` `` is refused
the same way, and a choice's whitespace is folded before it is stored.
