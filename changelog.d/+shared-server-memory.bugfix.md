A shared `ljos-mcp` could stay at several hundred MiB.
It gave memory back only after two minutes without any call.
Even then each of its threads could keep up to 64 MiB.
It now gives memory back every two minutes, between two calls, and
trims the memory of each thread as it is freed.
