`serve_until_stop` answers on a live loopback listener after `accept` returns `EAGAIN`.
`poll` reports `POLLIN`, a second `accept` on a `try_clone` takes the queued socket, and the next client receives the search body.
