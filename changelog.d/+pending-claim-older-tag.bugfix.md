`ljos note` and `ljos finish` drop a pending claim when the ticket is
`STARTED` under this conversation, the file names another tag of the
same seat, and the claim time is strictly newer than the file's mtime.
That time is `claimed_at`, or, when the card has none, the latest
`Claimed by` logbook line.
When that order cannot be read, the claim is retried.
