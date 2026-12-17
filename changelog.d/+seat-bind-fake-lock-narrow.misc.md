The fake `vissue` in the seat bind test catches only
`BlockingIOError`.
The lock test stops waiting for the fake after 30 seconds, kills it
and fails.
