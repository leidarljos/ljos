A test reads a long board of four-byte characters whole from the
start.
The test for a byte that is not UTF-8 checks the error kind and where
the bad byte sits.
