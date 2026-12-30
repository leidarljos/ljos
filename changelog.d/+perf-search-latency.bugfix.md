`ljos search` caches per-project tracker ticket metadata, `kept/` slot
rows, and workspace pack atom IDs under the seat state cache
directory.
Ticket projects are re-parsed only when their org files or setup files
change, `kept/` entries are validated via a single directory
descriptor and `fstatat`, and workspace IDs are reused while the pack
write stamp is unchanged.
`search_id_space` skips memory ID enumeration for ticket-only pages
and replaces linear deduplication with a hash set.
