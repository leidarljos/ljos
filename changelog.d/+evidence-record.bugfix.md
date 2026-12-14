`ljos evidence record -- COMMAND` runs the command and stores a passing run for the current tip, as the command reference says.
With `test` set in `.ljos/gates.toml`, a push whose tip has no passing run of that command now carries a warning that names it.
A force, delete or dry-run push does not add that warning.
