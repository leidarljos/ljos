The read-back of a timed-out note or claim on a sealed ticket stops with the call, so an MCP server no longer exits a minute after a tracker stall.
A playbook note that runs out of time is reported as a failure, so `ljos sitting` no longer prints the playbook as bound when the tracker never got it.
`ljos claim`, `ljos claim --next` and `ljos finish` report a tracker write that ran out of time as a tracker failure, not as a slow claim graph.
