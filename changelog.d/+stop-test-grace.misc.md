The two tests that stop a process group now give its trap 10 s before
the SIGKILL, in place of the 500 ms grace.
On a busy host the trap could run after 500 ms, so the tests failed
with no fault in the stop.
The test for a group that ignores SIGTERM keeps the 500 ms grace, and
now fails when the SIGKILL comes 5 s or more after the SIGTERM.
