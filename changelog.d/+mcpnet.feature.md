`ljos-mcp --listen ADDR:PORT` serves the same tools over Streamable HTTP at `/mcp`.
Every request carries `Authorization: Bearer`, and the token is the bytes in `--token-file`, a regular file of mode 0600 owned by the user running the process.
The file is opened with `O_NOFOLLOW`, and a symlink or a fifo is refused.
A trailing CR LF or LF in that file is dropped.
A present `Origin` outside the allow list is 403 before the bearer is checked.
A repeated or malformed `Authorization` header is 400 with `error="invalid_request"`.
A request body larger than 4 MiB is 413, including a chunked body.
`--tracker DIR` is the tracker copy the listener serves.
`git fetch` of that copy and `git merge` fold its commits into the main tracker.
`*.org merge=ljos-org` names the driver `ljos merge-org %O %A %B` when `issues.org` conflicts.
`SIGTERM`, `SIGINT` and `SIGHUP` stop the listener accepting and let the call in progress write its result.
The process then flushes the batch window's notes and exits 0.
