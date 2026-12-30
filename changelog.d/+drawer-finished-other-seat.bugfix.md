`ljos finish` names another seat when the claim-graph node is already
done, failed, or cancelled and the board still names that seat.
The sitting stays open.
When the first graph read succeeds, the lesson stays unfiled.
A `done` or `cancelled` finish with `--close` does not take that
refusal.
When the board names nobody, `ljos finish` and `ljos release` clear a
non-ledger snapshot the log has already released, drop the caller's
hold, and leave the finished node.
