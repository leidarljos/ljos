`ljos hook` no longer parses harness MCP configs, takes
`tmux-sock.lock`, probes `ljos-policyd --help`, or reads the whole
`seat-writes.log` on every tool call, and runs the command guard
before pack rule reads.
`ljos hookd` serves slow prompt and stop hooks on `hookd-slow.sock` so
they cannot starve fast tool gates on `hookd.sock`, and accepts
`--stay` for supervised user services.
