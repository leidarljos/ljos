`HABITAT_PROBE`, `BALLOT_PROBE` and `SITTING_TRACKER_RECALL` are public,
so a test stub can sleep under the wait ljos gives it.
The cold sitting test's stubs read those waits, and the cwd probe tests
stop a hung child after 20 s, above the 8 s bound one of them asserts.
