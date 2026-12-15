A read of which seat has a claim now waits for one tracker verb wait
at most.
That is 15 seconds when unset, where it used to be twice that.
A sitting gets a `LJOS_CALL_TIMEOUT` stall back again unless its claim
wall still has a whole timeout left.
Only a finish's claim graph wait still ends the process on that stall
when the timeout fits inside it.
