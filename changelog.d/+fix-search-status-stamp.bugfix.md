`pack_cache_stamp` reuses a `/v1/status` response already read during
the same `SearchCall` instead of issuing extra status requests during
search and `ljos_search`.
The loading-page and guard-shim unit tests isolate `PACKSET_URL` and
resolve a real `git` binary when wrapper shims appear ahead of it on
`PATH`.
