The hook that runs before every command no longer reads two files that
only grow.
The tool-call record holds one row for each session, runner and
cgroup.
The log of seat writes is cut to the newest row of each conversation
once it is longer than 1 MiB.
A long file from an older version is cut by the next command that
writes to it.
