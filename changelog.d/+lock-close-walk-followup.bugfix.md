The tracker's `git gc` now uses one 256-descriptor floor for both the
inherited-file close and the later table walk.
That floor still applies when the close falls back to a linear scan.
A scan that keeps two regular files leaves both open and still closes
the other regular files below its limit.
The copy started for `LJOS_HOOK_TRACE` closes an inherited
regular-file lock and still writes the trace file.
