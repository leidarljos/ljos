`a_restarted_writer_is_reached_on_the_next_call` leaves the first listener's accept loop when a stop flag is set.
The listener is nonblocking.
Each iteration reads the flag, then waits in `poll` with a timeout of 20ms, and `accept` runs when `revents` contains `POLLIN`.
The check waits up to one second for that thread to leave the loop and then joins.
If the wait expires, the check fails.
The new listener is offered 16 connections, each with a 200ms connect and a `poll` timeout of 20ms on a nonblocking probe, and `accept` runs when `POLLIN` is set.
If all 16 tries fail, the check fails.
