Startup raises soft `RLIMIT_NOFILE` toward 10,240 within the hard
limit in `ljos` and `ljos-mcp`, so macOS processes no longer stay at
the 256 default.
Descriptor scans extend past the highest open descriptor.
On macOS, inherited regular-file close uses `proc_pidinfo` before
falling back to a linear scan.
