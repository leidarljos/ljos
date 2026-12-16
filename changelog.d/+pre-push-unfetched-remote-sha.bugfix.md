`ljos git-hook pre-push` falls back to `local_sha --not --remotes`
when `remote_sha` is not yet fetched locally.
A push whose remote tip is still missing no longer fails with
`Invalid revision range`.
