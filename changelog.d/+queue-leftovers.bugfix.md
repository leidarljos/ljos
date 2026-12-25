A queued tracker write removes the half-written files that killed
writers left in the queue more than an hour ago.
A writer holds a lock on its temporary file, so the sweep also knows
that a writer in a container is gone.
